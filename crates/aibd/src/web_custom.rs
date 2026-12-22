//! 自訂畫面 甲 (DECISION-custom-screen-5b560-1211; SPEC-custom-screen-39ac5-1211-r1): the owner's
//! AI writes a style sheet, the page loads it last; nothing else of the page changes.
//!
//! Three folders in the data folder, all the account's (an AI of the same account can write them:
//! not a defense, GUIDE-same-user-ai-threat-model):
//! - `web/user.css`: the style in use (`GET /user.css`);
//! - `web-draft/user.css`: what the 畫面設計 seat writes (`GET /user-draft.css`, the 「看改好的」 tab);
//! - `web-versions/<name>/user.css`: every style that was in use or put aside. Only added to.
//!
//! The four acts (`web_state`, `web_apply`, `web_discard`, `web_restore`) are the built-in
//! page's in this pairing only: a user folder page, a pairing carried over an update, a seat's
//! token and the start-up token are refused (the caller is checked in `seat_input`).
//! Each change puts the style in use aside first (unless one with the same bytes is already
//! there), then writes by a temporary file and a rename: no file is removed.
//!
//! A style with `@font-face` or `@import` (afb95: a font can draw the page's codes as other
//! letters) is not served at all: the page gets an empty style, the built-in look.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const STATE: &str = "web_state";
pub const APPLY: &str = "web_apply";
pub const DISCARD: &str = "web_discard";
pub const RESTORE: &str = "web_restore";

/// The only file name of this release.
pub const NAME: &str = "user.css";
/// The largest style served or kept.
pub const MAX_CSS: u64 = 1024 * 1024;

/// Is this body one of the four acts, or `web_preview` ([`crate::web_preview`])?
pub fn is_act(body: &Value) -> bool {
    matches!(
        body.get("type").and_then(Value::as_str),
        Some(STATE | APPLY | DISCARD | RESTORE | crate::web_preview::ACT)
    )
}

/// Is a page refused the style's acts: a user folder page (or the built-in page while one is
/// there) or a pairing carried over an update (afb95 題 3; DECISION-custom-screen).
pub fn refused_to(user_page: bool, carried: bool) -> bool {
    user_page || carried
}

/// The three folders under the data folder.
#[derive(Debug, Clone)]
pub struct Dirs {
    pub live: PathBuf,
    pub draft: PathBuf,
    pub versions: PathBuf,
}

impl Dirs {
    pub fn under(data: &Path) -> Self {
        Dirs {
            live: data.join("web"),
            draft: data.join("web-draft"),
            versions: data.join("web-versions"),
        }
    }
}

/// Whether a style may be served, read strictly (aeb5c 9b426ed7ad M1): valid UTF-8 only (with or
/// without its byte order mark; a UTF-16 file is not, and a browser would read it as UTF-16),
/// no NUL, at most [`MAX_CSS`] bytes, and nowhere in the whole text `@import`, `@font-face` or an
/// at-rule name with a backslash (`@\69mport` is `@import` to a browser). Comments are not taken
/// out: a `/*` inside a string is no comment to a browser, so `/* @import */` is refused too.
pub fn css_ok(css: &[u8]) -> bool {
    if css.len() as u64 > MAX_CSS {
        return false;
    }
    let Ok(text) = std::str::from_utf8(css) else {
        return false;
    };
    if text.contains('\0') {
        return false;
    }
    let plain = text.to_ascii_lowercase();
    !(plain.contains("@import") || plain.contains("@font-face") || at_name_escaped(&plain))
}

/// Does an at-rule's name carry a backslash anywhere (`@\69mport`, `@i\6dport`)? CSS reads an
/// escape inside a name as the letter, so such a name is refused whatever it spells (afb95 r4 L2).
fn at_name_escaped(plain: &str) -> bool {
    plain.match_indices('@').any(|(i, _)| {
        plain[i + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '\\'))
            .any(|c| c == '\\')
    })
}

/// The bytes of `dir/user.css` when it is a plain file, else `None`. The folder is one the AI can
/// write to, so the name is opened once without following a link and that one handle is judged and
/// read: nothing can be put in its place between the look and the read (afb95 CA3 L1). A link (to a
/// file in the same folder or out of it), a folder or a fifo is never read.
pub fn read_css(dir: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let f = open_nofollow(&dir.join(NAME)).ok()?;
    if !plain(&f.metadata().ok()?) {
        return None;
    }
    let mut body = Vec::new();
    f.take(MAX_CSS + 1).read_to_end(&mut body).ok()?;
    (body.len() as u64 <= MAX_CSS).then_some(body)
}

/// Opens `p` for reading as itself: a link is not followed (Unix: refused; a fifo does not wait for
/// a writer).
#[cfg(unix)]
fn open_nofollow(p: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(p)
}

/// Opens `p` for reading as itself: a link or junction is opened as the reparse point, which
/// [`plain`] then refuses (not checked on a Windows machine yet).
#[cfg(windows)]
fn open_nofollow(p: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(p)
}

/// What was opened is a plain file: not a folder, a fifo or a device (Windows: no reparse point).
fn plain(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if m.file_attributes() & REPARSE_POINT != 0 {
            return false;
        }
    }
    m.is_file()
}

/// What `GET /user.css` or `/user-draft.css` sends: the style when it may be served, else empty.
pub fn served(dir: &Path) -> Vec<u8> {
    read_css(dir).filter(|b| css_ok(b)).unwrap_or_default()
}

fn sha16(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b)[..8]
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// `(year, month, day, hour, minute, second)` (UTC) of a unix time.
pub(crate) fn civil(secs: u64) -> (i64, i64, i64, u64, u64, u64) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // civil from days (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// `MMDDHHMM` (UTC) of a unix time.
pub fn stamp(secs: u64) -> String {
    let (_, m, d, h, mi, _) = civil(secs);
    format!("{m:02}{d:02}{h:02}{mi:02}")
}

/// `YYYY-MM-DDTHH:MM:SSZ` of a unix time.
pub fn iso(secs: u64) -> String {
    let (y, m, d, h, mi, s) = civil(secs);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// When `dir/user.css` was last written (ISO), if it is there.
fn written_at(dir: &Path) -> Option<String> {
    let t = std::fs::symlink_metadata(dir.join(NAME))
        .ok()?
        .modified()
        .ok()?;
    Some(iso(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs()))
}

/// One kept style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// `v3-12111530` (was in use), `unapplied-4-12111532` (a draft not taken),
    /// `off-5-12111540` (taken off by 回內建).
    pub name: String,
    pub n: u64,
    pub sha: String,
    pub bytes: u64,
}

/// The kept styles, by number.
pub fn kept(d: &Dirs) -> Vec<Kept> {
    let Ok(rd) = std::fs::read_dir(&d.versions) else {
        return Vec::new();
    };
    let mut out: Vec<Kept> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_owned();
            let n = number_of(&name)?;
            let b = read_css(&e.path())?;
            Some(Kept {
                sha: sha16(&b),
                bytes: b.len() as u64,
                name,
                n,
            })
        })
        .collect();
    out.sort_by_key(|k| k.n);
    out
}

/// The number in `v3-…`, `unapplied-4-…`, `off-5-…`.
fn number_of(name: &str) -> Option<u64> {
    let rest = name
        .strip_prefix('v')
        .or_else(|| name.strip_prefix("unapplied-"))
        .or_else(|| name.strip_prefix("off-"))?;
    rest.split_once('-')?.0.parse().ok()
}

/// The next number: one past every folder name there, read or not (a number is never used twice).
fn next_number(d: &Dirs) -> u64 {
    std::fs::read_dir(&d.versions)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter_map(|e| number_of(e.file_name().to_str()?))
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
        + 1
}

/// Write `bytes` as `dir/user.css` (the old file, if any, is replaced whole; it was put aside
/// before).
fn write_css(dir: &Path, bytes: &[u8]) -> Result<(), &'static str> {
    std::fs::create_dir_all(dir).map_err(|_| "web_not_written")?;
    write_new(dir, NAME, bytes).map_err(|_| "web_not_written")
}

/// Write `bytes` as `dir/name` by a new temporary file and a rename. The draft folder is one the
/// AI can write to: the temporary name is random and the file is made new without following a
/// link (an AI that put a link at a name it guessed makes the write fail, never lands it outside;
/// aeb5c 9b426ed7ad M2). The rename replaces a link at `name` itself, not what it points to.
fn write_new(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut r = [0u8; 8];
    getrandom::fill(&mut r).map_err(|_| std::io::Error::other("random"))?;
    let rnd: String = r.iter().map(|b| format!("{b:02x}")).collect();
    let tmp = dir.join(format!(".{name}.{rnd}.new"));
    let mut f = create_new_nofollow(&tmp)?;
    let written = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, dir.join(name))) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// A new file at `p`: refused when anything is there already, a link included (Unix O_NOFOLLOW).
#[cfg(unix)]
fn create_new_nofollow(p: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(p)
}

/// A new file at `p`: refused when anything is there already (create_new does not follow a link
/// on Windows either; not checked on a Windows machine yet).
#[cfg(windows)]
fn create_new_nofollow(p: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)
}

/// Keep `bytes` as a new folder `<prefix><n>-<stamp>`; its name.
fn keep(d: &Dirs, prefix: &str, bytes: &[u8], now: u64) -> Result<String, &'static str> {
    std::fs::create_dir_all(&d.versions).map_err(|_| "web_not_kept")?;
    let n = next_number(d);
    let name = format!("{prefix}{n}-{}", stamp(now));
    let dir = d.versions.join(&name);
    // a new folder only: never into one that is there
    std::fs::create_dir(&dir).map_err(|_| "web_not_kept")?;
    write_css(&dir, bytes).map_err(|_| "web_not_kept")?;
    Ok(name)
}

/// Put the style in use aside as a `v` folder, unless a `v` folder has the same bytes already.
fn keep_live(d: &Dirs, now: u64) -> Result<(), &'static str> {
    let Some(b) = read_css(&d.live) else {
        return Ok(());
    };
    let sha = sha16(&b);
    if kept(d)
        .iter()
        .any(|k| k.name.starts_with('v') && k.sha == sha)
    {
        return Ok(());
    }
    keep(d, "v", &b, now).map(|_| ())
}

/// Beside the kept styles: the AIB build (version + page hash) the style in use was put in under
/// (39ac5: the page says 「AIB 更新了，可能對不上」 when it differs). Its name has no number:
/// [`kept`] and [`next_number`] pass it by.
const IN_USE_BUILD: &str = ".in-use-build";

/// Mark the style just put in use with this AIB's build.
fn mark_in_use(d: &Dirs) -> Result<(), &'static str> {
    std::fs::create_dir_all(&d.versions).map_err(|_| "web_not_written")?;
    write_new(
        &d.versions,
        IN_USE_BUILD,
        crate::static_files::BUILD.as_bytes(),
    )
    .map_err(|_| "web_not_written")
}

/// The build the style in use was put in under, when it was put in by this or a later aibd.
fn in_use_build(d: &Dirs) -> Option<String> {
    let b = std::fs::read(d.versions.join(IN_USE_BUILD)).ok()?;
    (b.len() <= 200).then(|| String::from_utf8_lossy(&b).into_owned())
}

/// `web_state`: what is in use, the draft, the kept styles.
pub fn state(d: &Dirs) -> Value {
    let live = read_css(&d.live);
    let draft = read_css(&d.draft);
    let live_sha = live.as_deref().map(sha16);
    let list: Vec<Value> = kept(d)
        .iter()
        .map(|k| {
            json!({
                "name": k.name,
                "kind": if k.name.starts_with('v') { "applied" } else if k.name.starts_with("off-") { "off" } else { "unapplied" },
                "bytes": k.bytes,
                "sha": k.sha,
                "in_use": Some(&k.sha) == live_sha.as_ref(),
                "at": written_at(&d.versions.join(&k.name)),
            })
        })
        .collect();
    json!({
        "current": match &live { Some(_) => "user", None => "builtin" },
        "current_sha": live_sha,
        "current_bytes": live.as_ref().map(Vec::len),
        "current_served": live.as_deref().is_some_and(css_ok),
        "current_at": live.as_ref().and_then(|_| written_at(&d.live)),
        "current_aib": live.as_ref().and_then(|_| in_use_build(d)),
        "aib_now": crate::static_files::BUILD,
        "draft": {
            "exists": draft.is_some(),
            "at": draft.as_ref().and_then(|_| written_at(&d.draft)),
            "bytes": draft.as_ref().map(Vec::len),
            "differs": draft.is_some() && draft != live,
            "served": draft.as_deref().is_some_and(css_ok),
        },
        "versions": list,
    })
}

/// `web_apply`: the style in use is put aside, the draft becomes the style in use and is kept.
pub fn apply(d: &Dirs, now: u64) -> Result<Value, &'static str> {
    let draft = read_css(&d.draft).ok_or("web_no_draft")?;
    if !css_ok(&draft) {
        return Err("web_draft_refused");
    }
    keep_live(d, now)?;
    write_css(&d.live, &draft)?;
    keep_live(d, now)?;
    mark_in_use(d)?;
    Ok(state(d))
}

/// `web_discard`: the draft is kept as `unapplied-…`, then made the style in use again
/// (empty when the built-in look is in use).
pub fn discard(d: &Dirs, now: u64) -> Result<Value, &'static str> {
    let draft = read_css(&d.draft).ok_or("web_no_draft")?;
    keep(d, "unapplied-", &draft, now)?;
    let live = read_css(&d.live).unwrap_or_default();
    write_css(&d.draft, &live)?;
    Ok(state(d))
}

/// `web_restore`: a kept style (`to` its folder name) becomes the style in use, or `builtin`
/// takes the style in use off (it is moved into an `off-…` folder, not removed).
pub fn restore(d: &Dirs, to: &str, now: u64) -> Result<Value, &'static str> {
    if to == "builtin" {
        let Some(b) = read_css(&d.live) else {
            return Ok(state(d));
        };
        keep_live(d, now)?;
        std::fs::create_dir_all(&d.versions).map_err(|_| "web_not_kept")?;
        let name = format!("off-{}-{}", next_number(d), stamp(now));
        let dir = d.versions.join(&name);
        std::fs::create_dir(&dir).map_err(|_| "web_not_kept")?;
        std::fs::rename(d.live.join(NAME), dir.join(NAME)).map_err(|_| "web_not_written")?;
        // what was moved is what was read
        if read_css(&dir).as_deref() != Some(b.as_slice()) {
            return Err("web_not_written");
        }
        let _ = std::fs::remove_file(d.versions.join(IN_USE_BUILD));
        return Ok(state(d));
    }
    let k = kept(d)
        .into_iter()
        .find(|k| k.name == to)
        .ok_or("web_unknown_version")?;
    let b = read_css(&d.versions.join(&k.name)).ok_or("web_unknown_version")?;
    if !css_ok(&b) {
        return Err("web_version_refused");
    }
    keep_live(d, now)?;
    write_css(&d.live, &b)?;
    mark_in_use(d)?;
    Ok(state(d))
}

/// The words of each refusal code.
pub fn words(code: &str) -> &'static str {
    match code {
        "web_no_draft" => "there is no draft style (web-draft/user.css)",
        "web_draft_refused" => "the draft has @import or @font-face, or is too long: not applied",
        "web_version_refused" => "that kept style has @import or @font-face: not put back",
        "web_unknown_version" => "no kept style of that name",
        "web_not_kept" => "the style in use could not be put aside: nothing changed",
        "web_not_written" => "the style could not be written (a file held open?)",
        "page_only" => "the screen's style is changed from the built-in page in this pairing only",
        _ => "refused",
    }
}

/// One serialised change at a time.
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Run one act (the caller already checked it is the built-in page in this pairing).
pub async fn act(data: PathBuf, body: Value) -> (axum::http::StatusCode, Value) {
    use axum::http::StatusCode;
    let kind = body
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let to = body.get("to").and_then(Value::as_str).map(str::to_owned);
    let _g = LOCK.lock().await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let r = tokio::task::spawn_blocking(move || {
        let d = Dirs::under(&data);
        match kind.as_str() {
            STATE => Ok(state(&d)),
            APPLY => apply(&d, now),
            DISCARD => discard(&d, now),
            RESTORE => match to.as_deref() {
                Some(t)
                    if !t.is_empty() && !t.contains(['/', '\\', '\0']) && t != "." && t != ".." =>
                {
                    restore(&d, t, now)
                }
                _ => Err("web_unknown_version"),
            },
            _ => Err("web_unknown_act"),
        }
    })
    .await
    .unwrap_or(Err("web_not_written"));
    match r {
        Ok(v) => (StatusCode::OK, v),
        Err(code) => {
            let status = match code {
                "web_unknown_version" | "web_no_draft" => StatusCode::NOT_FOUND,
                "web_draft_refused" | "web_version_refused" | "web_unknown_act" => {
                    StatusCode::BAD_REQUEST
                }
                _ => StatusCode::CONFLICT,
            };
            (
                status,
                json!({ "code": code, "message": words(code), "request_id": crate::guard::request_id() }),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs() -> (tempfile::TempDir, Dirs) {
        let t = tempfile::tempdir().unwrap();
        let d = Dirs::under(t.path());
        (t, d)
    }

    fn put(dir: &Path, s: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(NAME), s).unwrap();
    }

    /// Every file under the three folders with its bytes (nothing is ever removed).
    fn files(d: &Dirs) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        for root in [&d.live, &d.draft, &d.versions] {
            let mut stack = vec![root.clone()];
            while let Some(p) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&p) else {
                    continue;
                };
                for e in rd.flatten() {
                    if e.path().is_dir() {
                        stack.push(e.path());
                    } else {
                        out.push((
                            e.path().display().to_string(),
                            std::fs::read(e.path()).unwrap(),
                        ));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn a_style_with_a_font_or_an_import_is_not_served() {
        assert!(css_ok(b":root{--bg:#001}"), "reason: plain_refused");
        for bad in [
            "@import url(x.css);",
            "@IMPORT 'x';",
            "@font-face{font-family:a;src:url(data:font/woff2;base64,AA)}",
            "/* */@import 'x';",
            "@\\69mport 'x';",
            "a{} @\\66ont-face{}",
            "@Font-Face{font-family:a}",
            "@i\\6dport 'x';",
            "@imp\\6f rt 'x';",
        ] {
            assert!(!css_ok(bad.as_bytes()), "reason: served {bad}");
        }
        // a backslash outside an at-rule's name, and an at-rule that is neither: served
        assert!(
            css_ok(br#"a::before{content:"\201C"}"#),
            "reason: escape_in_text_refused"
        );
        assert!(
            css_ok(b"@media (min-width:1px){a{color:red}}"),
            "reason: media_refused"
        );
        // a comment splits an at-rule's name: no at-rule, served
        assert!(css_ok(b"@im/**/port 'x';"), "reason: comment_split_refused");
        assert!(
            !css_ok(&vec![b' '; MAX_CSS as usize + 1]),
            "reason: too_long_served"
        );
        let (_t, d) = dirs();
        put(&d.live, "@import 'x';");
        assert!(served(&d.live).is_empty(), "reason: import_served");
        put(&d.live, "body{color:red}");
        assert_eq!(
            served(&d.live),
            b"body{color:red}",
            "reason: plain_not_served"
        );
    }

    #[test]
    fn apply_keeps_the_old_and_the_new_and_removes_nothing() {
        let (_t, d) = dirs();
        put(&d.live, "a{}");
        put(&d.draft, "b{}");
        let before = files(&d);
        let s = apply(&d, 1_765_430_000).unwrap();
        assert_eq!(
            std::fs::read(d.live.join(NAME)).unwrap(),
            b"b{}",
            "reason: not_applied"
        );
        let after = files(&d);
        for (p, b) in &before {
            // every style that was there is still there somewhere, its bytes whole (the path
            // alone is no proof: the style in use keeps its path with other bytes)
            assert!(after.iter().any(|(_, c)| c == b), "reason: lost {p}");
        }
        let names: Vec<String> = kept(&d).into_iter().map(|k| k.name).collect();
        assert_eq!(names.len(), 2, "reason: kept {names:?}");
        assert!(
            names.iter().all(|n| n.starts_with('v')),
            "reason: kind {names:?}"
        );
        assert_eq!(s["current"], "user");
        assert_eq!(s["draft"]["differs"], false, "reason: draft_differs");
    }

    #[test]
    fn two_in_one_minute_do_not_take_one_name() {
        let (_t, d) = dirs();
        for s in ["a{}", "b{}", "c{}"] {
            put(&d.draft, s);
            // a name used again is refused by the write itself (create_new): said as what it is
            let r = apply(&d, 1_765_430_000);
            assert!(r.is_ok(), "reason: name_taken_twice {r:?}");
        }
        let k = kept(&d);
        let mut names: Vec<&str> = k.iter().map(|k| k.name.as_str()).collect();
        names.dedup();
        assert_eq!(names.len(), k.len(), "reason: name_taken_twice");
        let ns: Vec<u64> = k.iter().map(|k| k.n).collect();
        assert!(
            ns.windows(2).all(|w| w[0] < w[1]),
            "reason: number_again {ns:?}"
        );
        assert_eq!(k.len(), 3, "reason: kept {k:?}");
    }

    #[test]
    fn discard_keeps_the_draft_and_puts_back_what_is_in_use() {
        let (_t, d) = dirs();
        put(&d.live, "a{}");
        put(&d.draft, "ai{}");
        discard(&d, 1_765_430_000).unwrap();
        assert_eq!(
            std::fs::read(d.draft.join(NAME)).unwrap(),
            b"a{}",
            "reason: draft_not_back"
        );
        assert_eq!(
            std::fs::read(d.live.join(NAME)).unwrap(),
            b"a{}",
            "reason: live_changed"
        );
        let k = kept(&d);
        assert!(
            k.iter()
                .any(|k| k.name.starts_with("unapplied-") && k.sha == sha16(b"ai{}")),
            "reason: draft_lost {k:?}"
        );
    }

    #[test]
    fn back_to_built_in_moves_the_style_aside_and_back_again() {
        let (_t, d) = dirs();
        put(&d.live, "body{display:none}");
        let s = restore(&d, "builtin", 1_765_430_000).unwrap();
        assert!(!d.live.join(NAME).exists(), "reason: still_in_use");
        assert_eq!(s["current"], "builtin");
        assert!(
            s["current_aib"].is_null(),
            "reason: builtin_has_a_build {s}"
        );
        assert_eq!(
            s["aib_now"],
            crate::static_files::BUILD,
            "reason: aib_now_other"
        );
        let v = kept(&d)
            .into_iter()
            .find(|k| k.name.starts_with('v'))
            .expect("reason: not_kept");
        assert_eq!(v.sha, sha16(b"body{display:none}"), "reason: kept_other");
        let s = restore(&d, &v.name, 1_765_430_060).unwrap();
        assert_eq!(
            s["current_aib"],
            crate::static_files::BUILD,
            "reason: put_back_without_its_build {s}"
        );
        assert!(
            kept(&d).iter().all(|k| k.name != IN_USE_BUILD),
            "reason: build_mark_listed"
        );
        assert_eq!(
            std::fs::read(d.live.join(NAME)).unwrap(),
            b"body{display:none}",
            "reason: not_put_back"
        );
        assert_eq!(
            restore(&d, "v99-01010000", 1_765_430_120),
            Err("web_unknown_version"),
            "reason: unknown_taken"
        );
    }

    #[test]
    fn a_kept_style_with_an_import_is_not_put_back() {
        let (_t, d) = dirs();
        put(&d.versions.join("v1-12110000"), "@import 'x';");
        assert_eq!(restore(&d, "v1-12110000", 1), Err("web_version_refused"));
        put(&d.draft, "@font-face{}");
        assert_eq!(apply(&d, 1), Err("web_draft_refused"));
        assert!(!d.live.join(NAME).exists(), "reason: applied");
    }

    #[test]
    fn only_the_style_file_is_taken_and_never_through_a_link() {
        let (t, d) = dirs();
        // CS5: the draft folder's other files stay there; only user.css is applied
        put(&d.draft, "a{}");
        std::fs::write(d.draft.join("evil.js"), "x").unwrap();
        std::fs::write(d.draft.join("index.html"), "<p>x</p>").unwrap();
        apply(&d, 1_765_430_000).unwrap();
        let live: Vec<String> = std::fs::read_dir(&d.live)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            live,
            vec![NAME.to_owned()],
            "reason: folder_copied {live:?}"
        );
        // a user.css that is a link out of its folder is not read
        let outside = t.path().join("secret.txt");
        std::fs::write(&outside, "body{}").unwrap();
        std::fs::create_dir_all(&d.draft).unwrap();
        std::fs::remove_file(d.draft.join(NAME)).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, d.draft.join(NAME)).unwrap();
            assert_eq!(read_css(&d.draft), None, "reason: link_read");
            // nor one that is a link to a file in the same folder: a link is never followed
            std::fs::remove_file(d.draft.join(NAME)).unwrap();
            std::fs::write(d.draft.join("other.css"), "body{}").unwrap();
            std::os::unix::fs::symlink(d.draft.join("other.css"), d.draft.join(NAME)).unwrap();
            assert_eq!(read_css(&d.draft), None, "reason: link_inside_read");
            // a folder or a fifo by that name is not read (a fifo with no writer would read as empty)
            std::fs::remove_file(d.draft.join(NAME)).unwrap();
            std::fs::create_dir(d.draft.join(NAME)).unwrap();
            assert_eq!(read_css(&d.draft), None, "reason: folder_read");
            std::fs::remove_dir(d.draft.join(NAME)).unwrap();
            nix::unistd::mkfifo(&d.draft.join(NAME), nix::sys::stat::Mode::S_IRWXU).unwrap();
            assert_eq!(read_css(&d.draft), None, "reason: fifo_read");
            // and a plain file there is, the same handle judged and read
            std::fs::remove_file(d.draft.join(NAME)).unwrap();
            std::fs::write(d.draft.join(NAME), "a{}").unwrap();
            assert_eq!(
                read_css(&d.draft),
                Some(b"a{}".to_vec()),
                "reason: plain_refused"
            );
        }
    }

    /// aeb5c 9b426ed7ad M1 a: a "/*" inside a string is no comment to a browser, so nothing is
    /// taken out as a comment; a comment naming @import is refused too.
    #[test]
    fn a_comment_mark_in_a_string_hides_nothing() {
        let s = "a{content:\"/*\"} @font-face{font-family:x;src:url(data:,x)} b{content:\"*/\"}";
        assert!(!css_ok(s.as_bytes()), "reason: string_comment_served");
        assert!(
            !css_ok(b"/* @import 'x'; */"),
            "reason: commented_import_served"
        );
    }

    /// aeb5c 9b426ed7ad M1 b: a browser reads a UTF-16 style (by its byte order mark) and the
    /// font in it; only UTF-8 is taken, with its own mark or without, and no NUL.
    #[test]
    fn a_utf16le_style_is_not_served() {
        let le: Vec<u8> = FACE.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(
            !css_ok(&[&[0xFF, 0xFE][..], &le].concat()),
            "reason: utf16le_served"
        );
        assert!(!css_ok(&le), "reason: utf16_no_bom_served");
        assert!(
            css_ok(b"\xEF\xBB\xBFa{color:red}"),
            "reason: utf8_bom_refused"
        );
    }

    #[test]
    fn a_utf16be_style_is_not_served() {
        let be: Vec<u8> = FACE.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert!(
            !css_ok(&[&[0xFE, 0xFF][..], &be].concat()),
            "reason: utf16be_served"
        );
        assert!(!css_ok(&be), "reason: utf16_no_bom_served");
    }

    const FACE: &str = "@font-face{font-family:x;src:url(data:,x)}";

    /// aeb5c M2: a random name the AI guessed right still never takes a write outside.
    #[cfg(unix)]
    #[test]
    fn a_new_file_is_never_opened_through_a_link() {
        let t = tempfile::tempdir().unwrap();
        let outside = t.path().join("outside.txt");
        std::fs::write(&outside, "keep").unwrap();
        let at = t.path().join(".user.css.guess.new");
        std::os::unix::fs::symlink(&outside, &at).unwrap();
        assert!(
            create_new_nofollow(&at).is_err(),
            "reason: opened_through_link"
        );
        assert_eq!(std::fs::read(&outside).unwrap(), b"keep");
    }

    /// A link the AI put at the old fixed temporary name is not written through (aeb5c M2).
    #[cfg(unix)]
    #[test]
    fn a_link_at_a_temporary_name_is_not_written_through() {
        let (t, d) = dirs();
        put(&d.live, "a{}");
        put(&d.draft, "ai{}");
        std::fs::create_dir_all(&d.versions).unwrap();
        let outside = t.path().join("outside.txt");
        std::fs::write(&outside, "keep").unwrap();
        for (dir, name) in [
            (&d.draft, NAME),
            (&d.live, NAME),
            (&d.versions, IN_USE_BUILD),
        ] {
            std::os::unix::fs::symlink(&outside, dir.join(format!(".{name}.new"))).unwrap();
        }
        // after each write: what the link points to is untouched
        let r = discard(&d, 1_765_430_000);
        assert_eq!(
            std::fs::read(&outside).unwrap(),
            b"keep",
            "reason: written_through_link"
        );
        assert!(r.is_ok(), "reason: link_blocked");
        let r = apply(&d, 1_765_430_100);
        assert_eq!(
            std::fs::read(&outside).unwrap(),
            b"keep",
            "reason: written_through_link"
        );
        assert!(r.is_ok(), "reason: link_blocked");
        assert_eq!(std::fs::read(d.draft.join(NAME)).unwrap(), b"a{}");
        assert_eq!(std::fs::read(d.live.join(NAME)).unwrap(), b"a{}");
        // and a write leaves no temporary file behind
        let left: Vec<String> = std::fs::read_dir(&d.draft)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".new") && n != &format!(".{NAME}.new"))
            .collect();
        assert!(left.is_empty(), "reason: temp_left {left:?}");
    }

    #[test]
    fn a_user_page_or_a_carried_pairing_is_refused() {
        assert!(!refused_to(false, false));
        assert!(refused_to(true, false), "reason: user_page_taken");
        assert!(refused_to(false, true), "reason: carried_taken");
    }

    #[test]
    fn iso_is_utc() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_765_430_000), "2025-12-11T05:13:20Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn stamp_is_month_day_hour_minute() {
        // 2025-12-11 05:13:20 UTC
        assert_eq!(stamp(1_765_430_000), "12110513");
        assert_eq!(stamp(0), "01010000");
    }

    #[test]
    fn only_the_four_acts_are_these() {
        for k in [STATE, APPLY, DISCARD, RESTORE, crate::web_preview::ACT] {
            assert!(is_act(&json!({ "type": k })), "reason: not_act {k}");
        }
        assert!(!is_act(&json!({ "type": "web_delete" })));
    }
}
