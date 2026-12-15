//! The custom slots' own icons (DESIGN-r40-ai-slots §9, 9ad07 12-16; Andy 01:4x 「底色與 icon
//! 有預設、也要可以自定，要支援 svg 動畫」).
//!
//! - `slot_icon_put {svg}`: the built-in page in this pairing (not a carried pairing's, not a user
//!   folder's; the caller checks) hands an SVG; aibd keeps only what [`crate::svg_clean::clean`]
//!   writes of it, the moving copy as `<sha256>.svg` and the still one as `<sha256>.still.svg` in
//!   its own `slot_icons` folder (owner only), the SHA-256 the moving copy's. 201 `{icon:
//!   "h:<sha256>", bytes, still_bytes, dropped}`; an SVG the cleaner refuses: 400 `svg_refused`
//!   with its `reason`; over [`crate::svg_clean::MAX`]: 413. `ai_slots` holds the `h:` id only.
//! - Past [`KEEP`] icons the oldest go, never one `ai_slots` names now ([`prune`]).
//! - `GET /api/v1/slot-icons/{id}` ([`read`]), `id` the 64 hex or the 64 hex and `-still`: to the
//!   built-in page and a carried pairing's page (§6: they draw the slots); a user folder page, a
//!   preview and any token but a page's: 403. `image/svg+xml`, `nosniff`, a CSP with no source
//!   (inline style only), `private, no-store`. The page draws it as an `<img>` of a `data:` URL.

use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use sha2::Digest;

use crate::api::AppState;
use crate::guard::request_id;

/// The act that keeps an icon.
pub const PUT: &str = "slot_icon_put";
/// The most icons kept (12 slots, three times over).
pub const KEEP: usize = 36;
/// The read route's CSP: nothing loads; its own `<style>` only.
pub const READ_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'";

/// aibd's own icon folder.
pub fn icons_dir(data: &Path) -> PathBuf {
    crate::folders::folder(data, "slot_icons")
}

/// 64 lowercase hex digits.
pub fn sha_ok(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// What was kept: the icon's SHA-256 and both copies' lengths.
#[derive(Debug, PartialEq, Eq)]
pub struct Kept {
    pub sha: String,
    pub bytes: usize,
    pub still_bytes: usize,
    pub dropped: Vec<String>,
}

/// Clean `svg` and keep both copies in `dir`.
pub fn keep(
    dir: &Path,
    svg: &[u8],
) -> Result<Result<Kept, crate::svg_clean::Refused>, std::io::Error> {
    let c = match crate::svg_clean::clean(svg) {
        Ok(c) => c,
        Err(r) => return Ok(Err(r)),
    };
    let sha = hex(&sha2::Sha256::digest(c.moving.as_bytes()));
    crate::platform::create_private_dir(dir)?;
    let _ = crate::folders::mark(dir);
    put_once(&dir.join(format!("{sha}.still.svg")), c.still.as_bytes())?;
    put_once(&dir.join(format!("{sha}.svg")), c.moving.as_bytes())?;
    Ok(Ok(Kept {
        sha,
        bytes: c.moving.len(),
        still_bytes: c.still.len(),
        dropped: c.dropped,
    }))
}

/// Write `bytes` at `p`, owner only, unless something is there (9ad07 12-16, page_prefs' rule):
/// the same bytes are left as they are; anything else (a broken copy, a link) is left too and the
/// write refused, `AlreadyExists`.
fn put_once(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Ok(m) => {
            if m.is_file() && std::fs::read(p)? == bytes {
                Ok(())
            } else {
                Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "a kept icon file is not what aibd wrote",
                ))
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            crate::platform::write_private_file(p, bytes)
        }
        Err(e) => Err(e),
    }
}

/// The `h:` ids `ai_slots` names now.
pub fn named(ai_slots: &Value) -> std::collections::HashSet<String> {
    ai_slots["slots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["icon"].as_str()?.strip_prefix("h:").map(str::to_owned))
        .collect()
}

/// Past `keep` icons in `dir`, the oldest (by the moving copy's time) go, never one in `held`.
pub fn prune(dir: &Path, held: &std::collections::HashSet<String>, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut all: Vec<(std::time::SystemTime, String)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let sha = name.strip_suffix(".svg").filter(|s| sha_ok(s))?.to_owned();
            let at = e.metadata().ok()?.modified().ok()?;
            Some((at, sha))
        })
        .collect();
    if all.len() <= keep {
        return;
    }
    all.sort();
    let over = all.len() - keep;
    for (_, sha) in all
        .into_iter()
        .filter(|(_, s)| !held.contains(s))
        .take(over)
    {
        let _ = std::fs::remove_file(dir.join(format!("{sha}.svg")));
        let _ = std::fs::remove_file(dir.join(format!("{sha}.still.svg")));
    }
}

/// `slot_icon_put` (the caller has checked it is the built-in page in this pairing).
pub async fn put_act(st: AppState, body: Value) -> Response {
    let only = body
        .as_object()
        .is_some_and(|o| o.keys().all(|k| matches!(k.as_str(), "type" | "svg")));
    let Some(svg) = body.get("svg").and_then(Value::as_str).filter(|_| only) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type, svg}",
        );
    };
    if svg.len() > crate::svg_clean::MAX {
        return refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            "an icon is at most 32 KB",
        );
    }
    let data = crate::registry::data_of(&st);
    let svg = svg.as_bytes().to_vec();
    let got = tokio::task::spawn_blocking(move || {
        let dir = icons_dir(&data);
        let r = keep(&dir, &svg)?;
        if r.is_ok() {
            let held = crate::page_prefs::get(&data, crate::page_prefs::AI_SLOTS)
                .map(|(v, _)| named(&v))
                .ok();
            // when ai_slots is not read, nothing goes
            if let Some(mut held) = held {
                if let Ok(k) = &r {
                    held.insert(k.sha.clone());
                }
                prune(&dir, &held, KEEP);
            }
        }
        Ok::<_, std::io::Error>(r)
    })
    .await;
    match got {
        Ok(Ok(Ok(k))) => {
            tracing::info!(icon = %k.sha, bytes = k.bytes, dropped = k.dropped.len(), "slot icon kept");
            (
                StatusCode::CREATED,
                Json(json!({
                    "icon": format!("h:{}", k.sha),
                    "bytes": k.bytes,
                    "still_bytes": k.still_bytes,
                    "dropped": k.dropped,
                })),
            )
                .into_response()
        }
        Ok(Ok(Err(crate::svg_clean::Refused(reason)))) => (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "code": "svg_refused",
                "reason": reason,
                "message": "the icon is not kept",
                "request_id": request_id(),
            })),
        )
            .into_response(),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "icon_file_broken",
            "a kept icon file is not what aibd wrote; it is left as it is",
        ),
        _ => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the icon was not kept",
        ),
    }
}

/// `GET /api/v1/slot-icons/{id}` (see the module).
pub async fn read(
    axum::extract::State(st): axum::extract::State<AppState>,
    axum::Extension(c): axum::Extension<crate::guard::Caller>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    let page_only = || {
        refuse(
            StatusCode::FORBIDDEN,
            "slot_icon_page_only",
            "an icon is read by the built-in page",
        )
    };
    let crate::guard::Caller::Page(page) = c else {
        return page_only();
    };
    if page.preview || crate::seat_input::held_as_user_page(&page).await {
        return page_only();
    }
    let (sha, still) = match id.strip_suffix("-still") {
        Some(s) => (s, true),
        None => (id.as_str(), false),
    };
    if !sha_ok(sha) {
        return refuse(StatusCode::NOT_FOUND, "slot_icon_not_found", "no such icon");
    }
    let file = icons_dir(&crate::registry::data_of(&st)).join(if still {
        format!("{sha}.still.svg")
    } else {
        format!("{sha}.svg")
    });
    let Ok(Ok(b)) = tokio::task::spawn_blocking(move || std::fs::read(file)).await else {
        return refuse(StatusCode::NOT_FOUND, "slot_icon_not_found", "no such icon");
    };
    // the moving copy is named by its SHA-256: one that is not is not given
    if !still && hex(&sha2::Sha256::digest(&b)) != sha {
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "icon_file_broken",
            "the kept icon file is not what aibd wrote",
        );
    }
    use axum::http::header;
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CONTENT_SECURITY_POLICY, READ_CSP),
            (header::CACHE_CONTROL, crate::media::READ_CACHE),
        ],
        b,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const ICON: &str = r#"<svg viewBox="0 0 16 16"><rect width="16" height="16"/><set attributeName="opacity" to="0.5"/><script>alert(1)</script></svg>"#;

    /// What is kept is the cleaner's writing, both copies, under the moving copy's SHA-256; a
    /// refused icon keeps nothing.
    #[test]
    fn an_icon_is_kept_as_cleaned_in_two_copies() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("slot_icons");
        let k = keep(&dir, ICON.as_bytes()).unwrap().unwrap();
        let moving = std::fs::read_to_string(dir.join(format!("{}.svg", k.sha))).unwrap();
        let still = std::fs::read_to_string(dir.join(format!("{}.still.svg", k.sha))).unwrap();
        let want: String = sha2::Sha256::digest(moving.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(k.sha, want, "reason: not_its_sha");
        assert!(
            !moving.contains("script") && moving.contains("<set "),
            "reason: kept_as_given {moving}"
        );
        assert!(
            !still.contains("<set") && still.contains("<rect"),
            "reason: still_moves {still}"
        );
        assert_eq!((k.bytes, k.still_bytes), (moving.len(), still.len()));
        assert_eq!(k.dropped, vec!["element script".to_string()]);
        // kept again: the same bytes are left; a file not aibd's is left and the keep refused
        assert_eq!(keep(&dir, ICON.as_bytes()).unwrap().unwrap().sha, k.sha);
        let moving_file = dir.join(format!("{}.svg", k.sha));
        std::fs::write(&moving_file, b"broken").unwrap();
        let e = keep(&dir, ICON.as_bytes()).unwrap_err();
        assert_eq!(
            e.kind(),
            std::io::ErrorKind::AlreadyExists,
            "reason: broken_overwritten"
        );
        assert_eq!(
            std::fs::read(&moving_file).unwrap(),
            b"broken",
            "reason: broken_overwritten"
        );
        let r = keep(&dir, b"<html></html>").unwrap();
        assert_eq!(r, Err(crate::svg_clean::Refused("not_svg")));
        // the icons only (a new macOS folder also holds its no-index mark)
        assert_eq!(
            std::fs::read_dir(&dir)
                .unwrap()
                .filter(|e| e
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".svg"))
                .count(),
            2,
            "reason: refused_kept"
        );
    }

    /// Past the limit the oldest go, never one ai_slots names.
    #[test]
    fn the_oldest_icons_go_but_never_one_in_use() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        let shas: Vec<String> = (0..5).map(|i| format!("{i:064x}")).collect();
        let base = std::time::SystemTime::now() - std::time::Duration::from_secs(100);
        for (i, s) in shas.iter().enumerate() {
            for f in [format!("{s}.svg"), format!("{s}.still.svg")] {
                let p = dir.join(f);
                std::fs::write(&p, b"x").unwrap();
                let at = base + std::time::Duration::from_secs(i as u64);
                std::fs::File::options()
                    .write(true)
                    .open(&p)
                    .unwrap()
                    .set_modified(at)
                    .unwrap();
            }
        }
        let slots =
            json!({"slots": [{"icon": format!("h:{}", shas[0])}, {"icon": "chief"}, {"icon": ""}]});
        let held = named(&slots);
        assert_eq!(held.len(), 1);
        prune(dir, &held, 3);
        let left: std::collections::BTreeSet<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        for (i, s) in shas.iter().enumerate() {
            let there =
                left.contains(&format!("{s}.svg")) && left.contains(&format!("{s}.still.svg"));
            // 0 is named, 1 and 2 the oldest others
            assert_eq!(
                there,
                !matches!(i, 1 | 2),
                "reason: pruned_wrong {i} {left:?}"
            );
        }
    }
}
