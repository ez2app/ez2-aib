//! `design_put {media_id, name?, note?}` (DESIGN-artifact-post-aibd r2; b58db, 9ad07
//! DESIGN-shot-editor §2: the screenshot window's 「🎨 進入設計」): a picture the built-in page
//! kept (`media_put` or `screen_capture`) is copied into `<pending>/design/`, where every seat
//! can read it, under a name aibd makes: `design-<YYYYMMDD>-<8 hex>.<png|jpg|webp|gif>` (its
//! real kind, afb95 r2 N2).
//!
//! - The built-in page in this pairing only (the caller checks; a seat token never reaches it).
//! - Only a picture the page kept itself ([`crate::media::from_page`]): one a seat posted is
//!   refused `not_page_media` (afb95 r2 N1).
//! - `name` (at most [`NAME_MAX`] characters) is a title only, never in the path; `note` (at most
//!   [`NOTE_MAX`]) likewise; neither may look like a secret, and neither is logged.
//! - The `design` folder is made with no link at any level, the copy written new (never over a
//!   file, never through a link): [`crate::fs_plain`].
//! - 201 `{path, file, mime, sha256, bytes, shared: true, name, artifact_id}`: `shared` because
//!   every seat can read it (afb95 r2 L1, the page says so before the press); `artifact_id` is
//!   null until artifact posts come (the next step of the same design).

use std::path::Path;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;

/// The act.
pub const PUT: &str = "design_put";
/// The folder in the shared pending folder.
pub const DIR: &str = "design";
/// A title at most (characters).
pub const NAME_MAX: usize = 80;
/// A note at most (characters).
pub const NOTE_MAX: usize = 200;

/// Why a save was refused: status, code, message (never quoting the name or the note).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub u16, pub &'static str, pub &'static str);

fn bad(m: &'static str) -> Refused {
    Refused(400, "invalid_request", m)
}

/// A title or a note when given: trimmed, at most `max` characters, no control character but a
/// line break in a note, nothing that looks like a secret.
fn words(body: &Value, key: &str, max: usize, lines: bool) -> Result<String, Refused> {
    let t = match body.get(key) {
        None | Some(Value::Null) => return Ok(String::new()),
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(_) => return Err(bad("name and note are text")),
    };
    if t.chars().count() > max {
        return Err(bad("name is at most 80 characters, note at most 200"));
    }
    if t.chars().any(|c| c.is_control() && !(lines && c == '\n')) {
        return Err(bad("name or note has a control character"));
    }
    if crate::chat_keep::secretish(&t) {
        return Err(Refused(
            400,
            "looks_like_secret",
            "this looks like a password or a token; it is not kept",
        ));
    }
    Ok(t)
}

/// The file's name: aibd's own, from the date and 4 random bytes, the extension of its kind.
fn file_name(date: &str, ext: &str) -> Result<String, Refused> {
    let mut r = [0u8; 4];
    getrandom::fill(&mut r).map_err(|_| Refused(500, "internal", "no name"))?;
    let hex: String = r.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("design-{date}-{hex}.{ext}"))
}

/// The save itself: `pending` the shared pending folder, `media` aibd's media folder.
pub fn save(pending: &Path, media: &Path, body: &Value) -> Result<Value, Refused> {
    let o = body.as_object().ok_or(bad("body must be a JSON object"))?;
    if !o
        .keys()
        .all(|k| matches!(k.as_str(), "type" | "media_id" | "name" | "note"))
    {
        return Err(bad("body must be {type, media_id, name?, note?}"));
    }
    let id = body
        .get("media_id")
        .and_then(Value::as_str)
        .filter(|id| crate::media::id_ok(id))
        .ok_or(bad("media_id is a kept picture's id"))?;
    let name = words(body, "name", NAME_MAX, false)?;
    // kept in the record of the artifact posts' step; read and checked now
    let _note = words(body, "note", NOTE_MAX, true)?;
    if !crate::media::from_page(id) {
        return Err(Refused(
            403,
            "not_page_media",
            "only a picture the page kept itself is saved for design",
        ));
    }
    let (_, bytes) = crate::media::find(media, id).ok_or(Refused(
        404,
        "media_not_found",
        "the picture is no longer kept; send it again",
    ))?;
    let mime =
        crate::media::sniff(&bytes).ok_or(Refused(404, "media_not_found", "not a picture"))?;
    let ext = crate::media::KINDS
        .iter()
        .find(|(m, _)| *m == mime)
        .map(|(_, e)| *e)
        .ok_or(Refused(404, "media_not_found", "not a picture"))?;
    let dir = crate::fs_plain::dir_in(pending, DIR).map_err(|_| {
        Refused(
            409,
            "design_folder_unsafe",
            "the design folder is not a plain folder (a link?); nothing was written",
        )
    })?;
    let date: String = crate::sessions::now_rfc3339()
        .chars()
        .take(10)
        .filter(char::is_ascii_digit)
        .collect();
    let file = file_name(&date, ext)?;
    let path = dir.join(&file);
    crate::fs_plain::write_new(&path, &bytes)
        .map_err(|_| Refused(500, "internal", "the picture was not saved"))?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "file": file,
        "mime": mime,
        "sha256": crate::media::sha_hex(&bytes),
        "bytes": bytes.len(),
        "shared": true,
        "name": name,
        "artifact_id": Value::Null,
    }))
}

/// `design_put` (the caller has checked it is the built-in page in this pairing).
pub async fn act(st: AppState, body: Value) -> Response {
    let media = crate::media::media_dir(&crate::registry::data_of(&st));
    let Some(pending) = crate::docs::root() else {
        return answer(Err(Refused(500, "internal", "no pending folder")));
    };
    let got = tokio::task::spawn_blocking(move || save(&pending, &media, &body))
        .await
        .unwrap_or(Err(Refused(500, "internal", "not saved")));
    answer(got)
}

fn answer(got: Result<Value, Refused>) -> Response {
    match got {
        Ok(v) => (StatusCode::CREATED, Json(v)).into_response(),
        Err(Refused(status, code, message)) => (
            StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            Json(json!({"code": code, "message": message,
                "request_id": crate::guard::request_id()})),
        )
            .into_response(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A picture by its first bytes (what media_put tells kinds by); its parts need not read.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0123456789";

    fn kept(media: &Path, page: bool) -> String {
        let (id, _) = crate::media::put(media, PNG, None).unwrap();
        if page {
            crate::media::mark_page(&id);
        }
        id
    }

    /// The page's picture is copied under aibd's own name (its kind's extension), the same bytes;
    /// the name given never reaches the path; the answer says it is shared.
    #[test]
    fn the_name_comes_from_aibd_never_from_the_page() {
        let (p, m) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let id = kept(m.path(), true);
        let v = save(
            p.path(),
            m.path(),
            &json!({"type": PUT, "media_id": id, "name": "../../evil", "note": "第一版\n給主人看"}),
        )
        .unwrap();
        let file = v["file"].as_str().unwrap();
        assert!(
            file.starts_with("design-") && file.ends_with(".png") && file.len() == 28,
            "reason: name_not_aibds {file}"
        );
        assert!(
            !v["path"].as_str().unwrap().contains("evil"),
            "reason: name_in_path"
        );
        let on_disk = p.path().join(DIR).join(file);
        assert_eq!(
            std::fs::read(&on_disk).unwrap(),
            std::fs::read(m.path().join(format!("{id}.png"))).unwrap(),
            "reason: not_the_same_picture"
        );
        assert_eq!(v["shared"], true, "reason: shared_not_said");
        assert_eq!(v["name"], "../../evil");
        assert_eq!(v["sha256"].as_str().unwrap().len(), 64);
        assert_eq!(
            std::fs::read_dir(p.path()).unwrap().count(),
            1,
            "reason: written_elsewhere"
        );
        // afb95 r2 N2: the extension is the picture's real kind
        let (jpg, _) = crate::media::put(m.path(), b"\xff\xd8\xff\xe0jpeg", None).unwrap();
        crate::media::mark_page(&jpg);
        let v = save(p.path(), m.path(), &json!({"type": PUT, "media_id": jpg})).unwrap();
        assert!(
            v["file"].as_str().unwrap().ends_with(".jpg") && v["mime"] == "image/jpeg",
            "reason: ext_not_its_kind {v}"
        );
    }

    /// A picture a seat posted (kept in the same folder, not by the page) is refused.
    #[test]
    fn only_a_picture_the_page_kept_is_saved() {
        let (p, m) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let seats = kept(m.path(), false);
        let e = save(p.path(), m.path(), &json!({"type": PUT, "media_id": seats})).unwrap_err();
        assert_eq!(e.1, "not_page_media", "reason: seat_media_saved");
        assert!(!p.path().join(DIR).exists(), "reason: seat_media_saved");
        let bad_id = save(
            p.path(),
            m.path(),
            &json!({"type": PUT, "media_id": "../x"}),
        );
        assert_eq!(bad_id.unwrap_err().1, "invalid_request");
        let extra = save(
            p.path(),
            m.path(),
            &json!({"type": PUT, "media_id": kept(m.path(), true), "path": "/tmp/x"}),
        );
        assert_eq!(
            extra.unwrap_err().1,
            "invalid_request",
            "reason: path_key_taken"
        );
        let secret = save(
            p.path(),
            m.path(),
            &json!({"type": PUT, "media_id": kept(m.path(), true), "note": "ghp_abcdefghijklmnopqrstuvwxyz0123"}),
        );
        assert_eq!(
            secret.unwrap_err().1,
            "looks_like_secret",
            "reason: secret_note_kept"
        );
        let long = save(
            p.path(),
            m.path(),
            &json!({"type": PUT, "media_id": kept(m.path(), true), "name": "名".repeat(NAME_MAX + 1)}),
        );
        assert_eq!(
            long.unwrap_err().1,
            "invalid_request",
            "reason: long_name_kept"
        );
    }

    /// N3 final rule (9ad07 / afb95): a note that is a key starting with `/` (with `/` inside)
    /// is refused like any other secret.
    #[test]
    fn a_note_that_is_a_key_starting_with_a_slash_is_refused() {
        let (p, m) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let r = save(
            p.path(),
            m.path(),
            &json!({"type": PUT, "media_id": kept(m.path(), true), "note": "/DiGwFEz8hqForyH/rOxzyd/x+E+CY3p7xf2ztMaKJy4="}),
        );
        assert_eq!(
            r.unwrap_err().1,
            "looks_like_secret",
            "reason: slash_key_note_kept"
        );
    }

    /// A `design` folder that is a link is refused and nothing is written through it.
    #[cfg(unix)]
    #[test]
    fn a_design_folder_that_is_a_link_is_refused() {
        let (p, m, elsewhere) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        std::os::unix::fs::symlink(elsewhere.path(), p.path().join(DIR)).unwrap();
        let e = save(
            p.path(),
            m.path(),
            &json!({"type": PUT, "media_id": kept(m.path(), true)}),
        )
        .unwrap_err();
        assert_eq!(e.1, "design_folder_unsafe", "reason: link_followed");
        assert_eq!(
            std::fs::read_dir(elsewhere.path()).unwrap().count(),
            0,
            "reason: link_followed"
        );
    }

    /// The same on Windows with a junction: the design folder, or the pending folder itself.
    #[cfg(windows)]
    #[test]
    fn a_design_folder_that_is_a_junction_is_refused() {
        let (p, m, elsewhere) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        crate::fs_plain::test_junction(&p.path().join(DIR), elsewhere.path());
        let up = p.path().join("up");
        crate::fs_plain::test_junction(&up, elsewhere.path());
        for pending in [p.path(), up.as_path()] {
            let e = save(
                pending,
                m.path(),
                &json!({"type": PUT, "media_id": kept(m.path(), true)}),
            )
            .unwrap_err();
            assert_eq!(e.1, "design_folder_unsafe", "reason: junction_followed");
        }
        assert_eq!(
            std::fs::read_dir(elsewhere.path()).unwrap().count(),
            0,
            "reason: junction_followed"
        );
    }
}
