//! Pictures the person hands to a seat (5b560 12-08, Andy 「截圖還是無法貼到對話框中」;
//! aeb5c RECEIPT-paste-image-repro-aeb5c-1208: the page half is on main, this is aibd's half,
//! redone on main after a9136's 11-21 BUNDLE-web-capture, whose store tables, screen capture
//! and WebP are not taken).
//!
//! - `media_put {png_base64}` or `{data_base64, mime?}`: the built-in page in this pairing keeps
//!   one picture (PNG, JPEG, WebP or GIF, told by its first bytes; a `mime` that says another
//!   kind is refused), at most [`PUT_MAX`] bytes, under a name aibd makes (`md_<16 hex>.<ext>`)
//!   in aibd's own `media` folder (`media.noindex` on a new macOS install). 201
//!   `{media_id, mime, bytes}`. The oldest go past [`KEEP_COUNT`] pictures or [`KEEP_BYTES`].
//! - `seat_input {…, media: [id …]}` and `thread_send {…, media: [id …]}` (1 to
//!   [`ATTACH_MAX`]): each picture is copied into the called seat's own folder, under
//!   [`ATTACH_DIR`], and its path is put under the words that seat is typed ([`with_pictures`]).
//!   A picture that is not there, or a copy that fails, sends nothing (`attach_failed`).
//!
//! Reads and writes never follow a link: a picture is read by aibd's own name only, a copy is
//! a new file (never over one), and [`ATTACH_DIR`] holds a `.gitignore` of `*` so a seat whose
//! folder is a repository does not commit the person's pictures.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::guard::request_id;

/// The act that keeps a picture.
pub const PUT: &str = "media_put";
/// One picture at most (SPEC-paste-image-thumbs-5b560-1208 5: 12 MB).
pub const PUT_MAX: usize = 12 * 1024 * 1024;
/// `POST /api/v1/act`'s body at most: one picture in base64 and its few other fields.
pub const ACT_BODY_MAX: usize = PUT_MAX / 3 * 4 + 64 * 1024;
/// Pictures kept at most; the oldest go first.
pub const KEEP_COUNT: usize = 200;
/// Bytes kept at most; the oldest go first.
pub const KEEP_BYTES: u64 = 512 * 1024 * 1024;
/// Pictures one text carries at most.
pub const ATTACH_MAX: usize = 4;
/// The folder in a seat's own folder the pictures handed to it go to.
pub const ATTACH_DIR: &str = "附圖";
/// What [`ATTACH_DIR`]'s `.gitignore` says: nothing in it is a repository's.
pub const IGNORE_ALL: &str = "*\n";

/// The kinds taken: MIME type and the file's extension.
pub const KINDS: [(&str, &str); 4] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/webp", "webp"),
    ("image/gif", "gif"),
];

/// The kind `b` is, by its first bytes; `None` for anything else.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if b.len() >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

fn ext_of(mime: &str) -> Option<&'static str> {
    KINDS.iter().find(|(m, _)| *m == mime).map(|(_, e)| *e)
}

/// `md_` and 16 lowercase hex digits: the only names a picture has.
pub fn id_ok(s: &str) -> bool {
    s.strip_prefix("md_").is_some_and(|h| {
        h.len() == 16
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// aibd's own media folder.
pub fn media_dir(data: &Path) -> PathBuf {
    crate::folders::folder(data, "media")
}

/// Where the pictures handed to a seat are written: `<seat folder>/附圖`, held open.
///
/// On unix (afb95 REVIEW-pr965 L1) the seat's folder is opened without following a link, 附圖 is
/// made and opened under that handle the same way, and every file is opened under 附圖's handle
/// (`openat`, create-new, no link followed): a folder swapped for a link after it was opened is
/// never written through.
///
/// On Windows (afb95 REVIEW-pr965-567822b5f2 L1: a junction needs no privilege there) the seat's
/// folder and 附圖 are held open, not through a reparse point, and without delete sharing (neither
/// can be renamed or removed while held); 附圖 must be the seat folder's own child by the
/// system's final path. Each file is opened by its path, not through a reparse point, and is
/// used only when its final path is 附圖's plus its name: one made anywhere else is taken back
/// by its handle before a byte is written. While 附圖 is held no folder above it can be renamed
/// (measured on andywin 12-08), but a junction already on the way is not held and can be pointed
/// elsewhere (afb95 REVIEW-pr965-e866a3fcf4 L1): there the final-path checks are the wall.
struct AttachDir {
    /// `<seat folder>/附圖`: the paths the seat is told.
    dir: PathBuf,
    #[cfg(unix)]
    fd: std::os::fd::OwnedFd,
    /// The seat's folder and 附圖, held; 附圖's final path.
    #[cfg(windows)]
    held: (std::fs::File, std::fs::File, Vec<u16>),
}

impl AttachDir {
    #[cfg(unix)]
    fn open(seat_dir: &Path) -> std::io::Result<Self> {
        use nix::fcntl::{openat, OFlag};
        use nix::sys::stat::Mode;
        use std::os::unix::fs::OpenOptionsExt;
        let seat = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_DIRECTORY | nix::libc::O_NOFOLLOW)
            .open(seat_dir)?;
        match nix::sys::stat::mkdirat(&seat, ATTACH_DIR, Mode::S_IRWXU) {
            Ok(()) | Err(nix::errno::Errno::EEXIST) => {}
            Err(e) => return Err(e.into()),
        }
        let fd = openat(
            &seat,
            ATTACH_DIR,
            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
            Mode::empty(),
        )?;
        Ok(Self {
            dir: seat_dir.join(ATTACH_DIR),
            fd,
        })
    }

    #[cfg(windows)]
    fn open(seat_dir: &Path) -> std::io::Result<Self> {
        Self::open_then(seat_dir, || {})
    }

    /// [`Self::open`], with `between` run once the seat's folder is held (a test swaps a junction
    /// above it there).
    #[cfg(windows)]
    fn open_then(seat_dir: &Path, between: impl FnOnce()) -> std::io::Result<Self> {
        let seat = win::hold_dir(seat_dir)?;
        between();
        let dir = seat_dir.join(ATTACH_DIR);
        match std::fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let attach = win::hold_dir(&dir)?;
        let at = aib_sys::fileid::final_path(&attach)?;
        if at != win::child(&aib_sys::fileid::final_path(&seat)?, ATTACH_DIR) {
            return Err(std::io::Error::other("not the seat folder's own"));
        }
        Ok(Self {
            dir,
            held: (seat, attach, at),
        })
    }

    /// A new file `name` in 附圖 (never over one, never through a link), flushed.
    fn write_new(&self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        #[cfg(unix)]
        let mut f = {
            use nix::fcntl::OFlag;
            use nix::sys::stat::Mode;
            let create = OFlag::O_WRONLY
                | OFlag::O_CREAT
                | OFlag::O_EXCL
                | OFlag::O_NOFOLLOW
                | OFlag::O_CLOEXEC;
            // under 附圖's own handle (aeb5c REVIEW-pr965 M1: by its path, a swap won 273 of 3000)
            let fd = nix::fcntl::openat(&self.fd, name, create, Mode::S_IRUSR | Mode::S_IWUSR)?;
            std::fs::File::from(fd)
        };
        #[cfg(windows)]
        let mut f = {
            use std::os::windows::fs::OpenOptionsExt;
            let f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .access_mode(win::GENERIC_WRITE | win::DELETE)
                .custom_flags(win::OPEN_REPARSE_POINT)
                .open(self.dir.join(name))?;
            if !self.is_mine(&f, name) {
                // made somewhere else: taken back by its handle, nothing written
                let _ = aib_sys::fileid::remove_open(&f);
                return Err(std::io::Error::other("not under 附圖"));
            }
            f
        };
        f.write_all(bytes)?;
        f.sync_all()
    }

    /// The bytes of `name` in 附圖 (a plain file, never through a link).
    fn read(&self, name: &str) -> std::io::Result<Vec<u8>> {
        #[cfg(unix)]
        {
            use nix::fcntl::{openat, OFlag};
            use nix::sys::stat::Mode;
            let fd = openat(
                &self.fd,
                name,
                OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
                Mode::empty(),
            )?;
            read_file(std::fs::File::from(fd))
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let f = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(win::OPEN_REPARSE_POINT)
                .open(self.dir.join(name))?;
            if f.metadata()?.file_type().is_symlink() || !self.is_mine(&f, name) {
                return Err(std::io::Error::other("not under 附圖"));
            }
            read_file(f)
        }
    }

    /// `f`, opened as `<附圖>/name`, is that file by the system's final path.
    #[cfg(windows)]
    fn is_mine(&self, f: &std::fs::File, name: &str) -> bool {
        aib_sys::fileid::final_path(f).is_ok_and(|p| p == win::child(&self.held.2, name))
    }
}

/// The Windows half of [`AttachDir`].
#[cfg(windows)]
mod win {
    use std::path::Path;

    // winnt.h / winbase.h: public values (aibd has no windows-sys of its own)
    pub const GENERIC_WRITE: u32 = 0x4000_0000;
    pub const DELETE: u32 = 0x0001_0000;
    pub const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    /// FILE_SHARE_READ | FILE_SHARE_WRITE, never FILE_SHARE_DELETE: a held folder cannot be
    /// renamed or removed.
    const SHARE_NO_DELETE: u32 = 0x1 | 0x2;

    /// The folder `d` itself (not through a junction or link), held open.
    pub fn hold_dir(d: &Path) -> std::io::Result<std::fs::File> {
        use std::os::windows::fs::OpenOptionsExt;
        let f = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_NO_DELETE)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(d)?;
        let m = f.metadata()?;
        if !m.is_dir() || m.file_type().is_symlink() {
            return Err(std::io::Error::other("not a plain folder"));
        }
        Ok(f)
    }

    /// `parent\name` as a final path.
    pub fn child(parent: &[u16], name: &str) -> Vec<u16> {
        let mut p = parent.to_vec();
        p.push(u16::from(b'\\'));
        p.extend(name.encode_utf16());
        p
    }
}

/// A new file `dir/file` (never over a file or through a link), flushed.
fn write_new(dir: &Path, file: &str, bytes: &[u8]) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);
    }
    let mut f = o.open(dir.join(file))?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// A plain file's bytes (never through a link), at most [`PUT_MAX`].
fn read_plain(p: &Path) -> std::io::Result<Vec<u8>> {
    #[cfg(unix)]
    let f = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(p)?
    };
    #[cfg(not(unix))]
    let f = {
        if std::fs::symlink_metadata(p)?.file_type().is_symlink() {
            return Err(std::io::Error::other("a link"));
        }
        std::fs::File::open(p)?
    };
    read_file(f)
}

/// An opened file's bytes when it is a plain file of at most [`PUT_MAX`].
fn read_file(f: std::fs::File) -> std::io::Result<Vec<u8>> {
    if !f.metadata()?.is_file() {
        return Err(std::io::Error::other("not a plain file"));
    }
    let mut b = Vec::new();
    f.take(PUT_MAX as u64 + 1).read_to_end(&mut b)?;
    if b.len() > PUT_MAX {
        return Err(std::io::Error::other("too large"));
    }
    Ok(b)
}

/// The kept picture `id` in `dir`: its file name and bytes.
pub fn find(dir: &Path, id: &str) -> Option<(String, Vec<u8>)> {
    if !id_ok(id) {
        return None;
    }
    KINDS.iter().find_map(|(mime, ext)| {
        let file = format!("{id}.{ext}");
        let b = read_plain(&dir.join(&file)).ok()?;
        (sniff(&b) == Some(*mime)).then_some((file, b))
    })
}

/// Keep `bytes` in `dir`: the new picture's id and kind, or why not.
pub fn put(
    dir: &Path,
    bytes: &[u8],
    mime: Option<&str>,
) -> Result<(String, &'static str), &'static str> {
    if bytes.is_empty() {
        return Err("not_a_picture");
    }
    if bytes.len() > PUT_MAX {
        return Err("too_large");
    }
    let kind = sniff(bytes).ok_or("not_a_picture")?;
    if mime.is_some_and(|m| m != kind) {
        return Err("type_mismatch");
    }
    let ext = ext_of(kind).ok_or("not_a_picture")?;
    crate::folders::ensure(dir).map_err(|_| "internal")?;
    let id = crate::sessions::new_id("md_").map_err(|_| "internal")?;
    let file = format!("{id}.{ext}");
    write_new(dir, &file, bytes).map_err(|_| "internal")?;
    prune(dir, &file, KEEP_COUNT, KEEP_BYTES);
    Ok((id, kind))
}

/// Past `count` pictures or `bytes`, the oldest go; `keep` (the one just kept) never.
pub fn prune(dir: &Path, keep: &str, count: usize, bytes: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut all: Vec<(std::time::SystemTime, String, u64)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let (id, ext) = name.split_once('.')?;
            if !id_ok(id) || ext_of_ext(ext).is_none() {
                return None;
            }
            let m = std::fs::symlink_metadata(e.path()).ok()?;
            m.is_file()
                .then(|| (m.modified().unwrap_or(std::time::UNIX_EPOCH), name, m.len()))
        })
        .collect();
    // the one just kept counts first, then the rest newest first; what is past the limits goes
    let (mut n, mut total) = (0usize, 0u64);
    if let Some((_, _, len)) = all.iter().find(|(_, name, _)| name == keep) {
        n = 1;
        total = *len;
    }
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, name, len) in all {
        if name == keep {
            continue;
        }
        if n < count && total + len <= bytes {
            n += 1;
            total += len;
        } else {
            let _ = std::fs::remove_file(dir.join(&name));
        }
    }
}

fn ext_of_ext(ext: &str) -> Option<&'static str> {
    KINDS.iter().find(|(_, e)| *e == ext).map(|(m, _)| *m)
}

/// `media` of a body: `None` when absent, the ids when 1..=[`ATTACH_MAX`] of aibd's.
pub fn attach_ids(v: Option<&Value>) -> Result<Option<Vec<String>>, &'static str> {
    let Some(v) = v else { return Ok(None) };
    let a = v.as_array().ok_or("media")?;
    if a.is_empty() || a.len() > ATTACH_MAX {
        return Err("media");
    }
    let ids: Vec<String> = a
        .iter()
        .map(|x| x.as_str().filter(|i| id_ok(i)).map(str::to_owned))
        .collect::<Option<_>>()
        .ok_or("media")?;
    Ok(Some(ids))
}

/// Copy the kept pictures `ids` from `media` into `<seat_dir>/附圖/` under their own names: a
/// new file, never through a link; the same picture again is the file already there. The seat's
/// folder must be there already (never made here). The paths, in order.
pub fn attach(media: &Path, seat_dir: &Path, ids: &[String]) -> Result<Vec<PathBuf>, &'static str> {
    let mut got = Vec::new();
    for id in ids {
        got.push(find(media, id).ok_or("not_found")?);
    }
    let into = AttachDir::open(seat_dir).map_err(|_| "seat_folder")?;
    match into.write_new(".gitignore", IGNORE_ALL.as_bytes()) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err("seat_folder"),
    }
    let mut out = Vec::new();
    for (file, b) in got {
        match into.write_new(&file, &b) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if into.read(&file).ok().as_deref() != Some(&b[..]) {
                    return Err("seat_folder");
                }
            }
            Err(_) => return Err("seat_folder"),
        }
        out.push(into.dir.join(&file));
    }
    Ok(out)
}

/// The text typed to a seat with its pictures: one path a line under the person's words.
pub fn with_pictures(text: &str, paths: &[PathBuf]) -> String {
    let mut t = text.to_owned();
    t.push_str("\n\n[附圖]");
    for p in paths {
        t.push('\n');
        t.push_str(&p.display().to_string());
    }
    t
}

/// The seat's own folder, as its row says (`None`: no such seat).
pub async fn seat_dir(st: &AppState, seat_id: &str) -> Option<PathBuf> {
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    let meta = tokio::task::spawn_blocking(move || store.seat_meta(&id))
        .await
        .ok()?
        .ok()??;
    Some(PathBuf::from(meta.cwd))
}

/// Copy `ids` into the seat's folder off the async threads.
pub async fn attach_to(
    st: &AppState,
    seat_id: &str,
    ids: &[String],
) -> Result<Vec<PathBuf>, &'static str> {
    let dir = seat_dir(st, seat_id).await.ok_or("seat_folder")?;
    let (media, ids) = (media_dir(&crate::registry::data_of(st)), ids.to_vec());
    tokio::task::spawn_blocking(move || attach(&media, &dir, &ids))
        .await
        .unwrap_or(Err("internal"))
}

/// The answer to a refused attach: nothing was sent.
pub fn attach_refused(code: &str) -> Response {
    if code == "not_found" {
        return refuse(StatusCode::NOT_FOUND, "not_found", "no such picture");
    }
    refuse(
        StatusCode::CONFLICT,
        "attach_failed",
        "the picture was not put into the seat's folder; nothing was sent",
    )
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

/// `media_put` (the caller has checked it is the built-in page in this pairing).
pub async fn put_act(st: AppState, body: Value) -> Response {
    let o = body.as_object();
    let only = o.is_some_and(|o| {
        o.keys()
            .all(|k| matches!(k.as_str(), "type" | "png_base64" | "data_base64" | "mime"))
    });
    let png = body.get("png_base64").and_then(Value::as_str);
    let data = body.get("data_base64").and_then(Value::as_str);
    let mime = body.get("mime").and_then(Value::as_str);
    let (b64, mime) = match (png, data) {
        (Some(b), None) if only && body.get("mime").is_none() => (b, Some("image/png")),
        (None, Some(b)) if only && (mime.is_some() || body.get("mime").is_none()) => (b, mime),
        _ => {
            return refuse(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "body must be {type, png_base64} or {type, data_base64, mime?}",
            )
        }
    };
    if b64.len() > PUT_MAX / 3 * 4 + 4 {
        return refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            "a picture is at most 12 MB",
        );
    }
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) else {
        return refuse(StatusCode::BAD_REQUEST, "invalid_request", "not base64");
    };
    let dir = media_dir(&crate::registry::data_of(&st));
    let mime = mime.map(str::to_owned);
    let got = tokio::task::spawn_blocking(move || {
        let r = put(&dir, &bytes, mime.as_deref());
        r.map(|(id, kind)| (id, kind, bytes.len()))
    })
    .await
    .unwrap_or(Err("internal"));
    match got {
        Ok((id, kind, len)) => (
            StatusCode::CREATED,
            Json(json!({"media_id": id, "mime": kind, "bytes": len})),
        )
            .into_response(),
        Err("too_large") => refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            "a picture is at most 12 MB",
        ),
        Err(c @ ("not_a_picture" | "type_mismatch")) => refuse(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            c,
            "a picture is PNG, JPEG, WebP or GIF, and mime (when given) says the same",
        ),
        Err(_) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the picture was not kept",
        ),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn png(n: usize) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.resize(8 + n, 5);
        b
    }

    #[test]
    fn a_picture_is_told_by_its_first_bytes() {
        assert_eq!(sniff(&png(0)), Some("image/png"));
        assert_eq!(sniff(&[0xff, 0xd8, 0xff]), Some("image/jpeg"));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBP"), Some("image/webp"));
        assert_eq!(sniff(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(sniff(b"RIFF\0\0\0WEBP"), None, "reason: short_webp");
        assert_eq!(sniff(b"GIF87a"), Some("image/gif"));
        assert_eq!(sniff(b"GIF89a"), Some("image/gif"));
        assert_eq!(sniff(b"GIF90a"), None);
        assert_eq!(sniff(b"\x89PNG\r\n\x1a"), None, "reason: short_png");
        assert_eq!(sniff(&[0xff, 0xd8]), None);
        assert_eq!(sniff(b"<svg/>"), None);
        assert_eq!(sniff(b""), None);
    }

    #[test]
    fn a_picture_name_is_md_and_sixteen_lowercase_hex() {
        assert!(id_ok("md_0123456789abcdef"));
        assert!(!id_ok("md_0123456789ABCDEF"));
        assert!(!id_ok("md_0123456789abcde"));
        assert!(!id_ok("md_0123456789abcdef0"));
        assert!(!id_ok("mx_0123456789abcdef"));
        assert!(!id_ok("md_0123456789abcdeg"));
        assert!(!id_ok("md_../../etc/passw"));
    }

    #[test]
    fn a_picture_is_kept_under_aibds_name_and_only_the_four_kinds() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("media");
        let (id, kind) = put(&dir, &png(10), None).unwrap();
        assert_eq!(kind, "image/png");
        assert!(id_ok(&id), "{id}");
        let file = dir.join(format!("{id}.png"));
        assert_eq!(std::fs::read(&file).unwrap(), png(10));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "reason: file_mode");
        }
        assert_eq!(find(&dir, &id), Some((format!("{id}.png"), png(10))));
        assert_eq!(
            put(&dir, &png(10), Some("image/jpeg")),
            Err("type_mismatch")
        );
        assert_eq!(
            put(&dir, &png(10), Some("image/png")).map(|r| r.1),
            Ok("image/png")
        );
        assert_eq!(put(&dir, b"", None), Err("not_a_picture"));
        assert_eq!(
            put(&dir, b"<svg/>", Some("image/svg+xml")),
            Err("not_a_picture")
        );
        assert_eq!(
            put(&dir, &png(PUT_MAX - 8), None).map(|r| r.1),
            Ok("image/png")
        );
        assert_eq!(put(&dir, &png(PUT_MAX - 7), None), Err("too_large"));
    }

    #[test]
    fn a_picture_is_found_by_its_own_name_and_kind_only() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let id = "md_0123456789abcdef";
        assert_eq!(find(dir, id), None);
        // a file of that name that is not that kind: not found
        std::fs::write(dir.join(format!("{id}.jpg")), png(1)).unwrap();
        assert_eq!(find(dir, id), None, "reason: kind_not_checked");
        std::fs::write(dir.join(format!("{id}.gif")), b"GIF89a..").unwrap();
        assert_eq!(find(dir, id).map(|f| f.0), Some(format!("{id}.gif")));
        assert_eq!(find(dir, "md_0123456789ABCDEF"), None);
        // larger than a picture can be: not read
        let big = "md_1111111111111111";
        std::fs::write(dir.join(format!("{big}.png")), png(PUT_MAX - 7)).unwrap();
        assert_eq!(find(dir, big), None, "reason: big_read");
        #[cfg(unix)]
        {
            let real = dir.join("real.png");
            std::fs::write(&real, png(1)).unwrap();
            let linked = "md_2222222222222222";
            std::os::unix::fs::symlink(&real, dir.join(format!("{linked}.png"))).unwrap();
            assert_eq!(find(dir, linked), None, "reason: link_followed");
        }
    }

    #[test]
    fn past_the_limits_the_oldest_go_and_the_new_one_stays() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let t0 = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let names: Vec<String> = (0..5)
            .map(|i| format!("md_000000000000000{i}.png"))
            .collect();
        for (i, n) in names.iter().enumerate() {
            let f = std::fs::File::create(dir.join(n)).unwrap();
            f.set_len(10).unwrap();
            f.set_modified(t0 + std::time::Duration::from_secs(i as u64))
                .unwrap();
        }
        std::fs::write(dir.join("other.txt"), "x").unwrap();
        // the oldest is the one just kept (a clock that went back): it stays
        prune(dir, &names[0], 3, 1000);
        let left = |dir: &Path| {
            let mut v: Vec<String> = std::fs::read_dir(dir)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().into_string().unwrap())
                .collect();
            v.sort();
            v
        };
        assert_eq!(
            left(dir),
            vec![
                names[0].clone(),
                names[3].clone(),
                names[4].clone(),
                "other.txt".into()
            ],
            "reason: count_limit"
        );
        // bytes: 25 keep the new one and the newest other only
        prune(dir, &names[0], 10, 25);
        assert_eq!(
            left(dir),
            vec![names[0].clone(), names[4].clone(), "other.txt".into()],
            "reason: bytes_limit"
        );
        // within both: nothing goes
        prune(dir, &names[0], 2, 20);
        assert_eq!(left(dir).len(), 3, "reason: within_limits");
    }

    #[test]
    fn media_is_one_to_four_of_aibds_names() {
        let ok = "md_0123456789abcdef";
        assert_eq!(attach_ids(None), Ok(None));
        assert_eq!(
            attach_ids(Some(&json!([ok]))),
            Ok(Some(vec![ok.to_owned()]))
        );
        assert_eq!(
            attach_ids(Some(&json!([ok, ok, ok, ok]))).map(|v| v.map(|v| v.len())),
            Ok(Some(4))
        );
        for bad in [
            json!([]),
            json!([ok, ok, ok, ok, ok]),
            json!(ok),
            json!([1]),
            json!(["md_x"]),
            json!(null),
        ] {
            assert_eq!(attach_ids(Some(&bad)), Err("media"), "{bad}");
        }
    }

    #[test]
    fn pictures_are_copied_into_the_seats_folder_never_through_a_link() {
        let d = tempfile::tempdir().unwrap();
        let media = d.path().join("media");
        let (id, _) = put(&media, &png(3), None).unwrap();
        let (id2, _) = put(&media, b"GIF89a12", None).unwrap();
        let seat = d.path().join("seat");
        // no folder for the seat: not made here
        assert_eq!(
            attach(&media, &seat, std::slice::from_ref(&id)),
            Err("seat_folder")
        );
        assert!(!seat.exists(), "reason: seat_folder_made");
        std::fs::create_dir(&seat).unwrap();
        let got = attach(&media, &seat, &[id2.clone(), id.clone()]).unwrap();
        let dir = seat.join(ATTACH_DIR);
        assert_eq!(
            got,
            vec![
                dir.join(format!("{id2}.gif")),
                dir.join(format!("{id}.png"))
            ]
        );
        assert_eq!(std::fs::read(&got[1]).unwrap(), png(3));
        assert_eq!(
            std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
            IGNORE_ALL
        );
        // again: the same file is fine; another file under that name is not overwritten
        assert_eq!(
            attach(&media, &seat, std::slice::from_ref(&id))
                .unwrap()
                .len(),
            1
        );
        std::fs::write(&got[1], b"changed").unwrap();
        assert_eq!(
            attach(&media, &seat, std::slice::from_ref(&id)),
            Err("seat_folder")
        );
        assert_eq!(std::fs::read(&got[1]).unwrap(), b"changed");
        // one missing: nothing copied at all
        let fresh = d.path().join("fresh");
        std::fs::create_dir(&fresh).unwrap();
        let missing = "md_ffffffffffffffff".to_owned();
        assert_eq!(
            attach(&media, &fresh, &[id.clone(), missing]),
            Err("not_found")
        );
        assert!(
            !fresh.join(ATTACH_DIR).exists(),
            "reason: copied_before_all_found"
        );
        #[cfg(unix)]
        {
            // the seat's folder or its 附圖 a link: refused, nothing written there
            let away = d.path().join("away");
            std::fs::create_dir(&away).unwrap();
            let linked = d.path().join("linked");
            std::os::unix::fs::symlink(&away, &linked).unwrap();
            assert_eq!(
                attach(&media, &linked, std::slice::from_ref(&id)),
                Err("seat_folder")
            );
            let s2 = d.path().join("s2");
            std::fs::create_dir(&s2).unwrap();
            std::os::unix::fs::symlink(&away, s2.join(ATTACH_DIR)).unwrap();
            assert_eq!(
                attach(&media, &s2, std::slice::from_ref(&id)),
                Err("seat_folder")
            );
            assert_eq!(
                std::fs::read_dir(&away).unwrap().count(),
                0,
                "reason: through_link"
            );
            // a picture's name in 附圖 a link to elsewhere: not written through
            let s3 = d.path().join("s3");
            std::fs::create_dir_all(s3.join(ATTACH_DIR)).unwrap();
            let target = d.path().join("target.png");
            std::os::unix::fs::symlink(&target, s3.join(ATTACH_DIR).join(format!("{id}.png")))
                .unwrap();
            assert_eq!(
                attach(&media, &s3, std::slice::from_ref(&id)),
                Err("seat_folder")
            );
            assert!(!target.exists(), "reason: written_through_link");
        }
    }

    /// afb95 REVIEW-pr965 L1: 附圖 swapped for a link after aibd opened it is not written
    /// through; the picture lands in the folder aibd opened.
    #[cfg(unix)]
    #[test]
    fn a_folder_swapped_for_a_link_after_it_was_opened_is_not_written_through() {
        let d = tempfile::tempdir().unwrap();
        let seat = d.path().join("seat");
        std::fs::create_dir(&seat).unwrap();
        let into = AttachDir::open(&seat).unwrap();
        let away = d.path().join("away");
        std::fs::create_dir(&away).unwrap();
        std::fs::rename(seat.join(ATTACH_DIR), d.path().join("moved")).unwrap();
        std::os::unix::fs::symlink(&away, seat.join(ATTACH_DIR)).unwrap();
        into.write_new("md_0123456789abcdef.png", &png(1)).unwrap();
        assert_eq!(
            std::fs::read_dir(&away).unwrap().count(),
            0,
            "reason: through_link"
        );
        assert_eq!(
            std::fs::read(d.path().join("moved").join("md_0123456789abcdef.png")).unwrap(),
            png(1)
        );
        assert_eq!(into.read("md_0123456789abcdef.png").unwrap(), png(1));
    }

    /// afb95 REVIEW-pr965-567822b5f2 L1 (Windows): a junction anywhere on the way never gets a
    /// picture written through: the seat's folder or 附圖 a junction is refused; once opened,
    /// neither 附圖 nor a folder above it can be moved, so no junction can be put on the way.
    #[cfg(windows)]
    #[test]
    fn on_windows_a_junction_on_the_way_never_gets_a_picture_written_through() {
        let d = tempfile::tempdir().unwrap();
        let media = d.path().join("media");
        let (id, _) = put(&media, &png(2), None).unwrap();
        let one = std::slice::from_ref(&id);
        let away = d.path().join("away");
        std::fs::create_dir_all(away.join("seat").join(ATTACH_DIR)).unwrap();
        let away_abs = std::fs::canonicalize(&away).unwrap();
        let empty = |p: &Path| std::fs::read_dir(p).unwrap().count() == 0;
        // the seat's folder a junction
        let linked = d.path().join("linked");
        aib_sys::winlink::junction(&linked, &away_abs).unwrap();
        assert_eq!(attach(&media, &linked, one), Err("seat_folder"));
        assert!(!away.join(ATTACH_DIR).exists(), "reason: through_junction");
        // 附圖 a junction
        let s2 = d.path().join("s2");
        std::fs::create_dir(&s2).unwrap();
        aib_sys::winlink::junction(&s2.join(ATTACH_DIR), &away_abs).unwrap();
        assert_eq!(attach(&media, &s2, one), Err("seat_folder"));
        assert_eq!(
            std::fs::read_dir(&away).unwrap().count(),
            1,
            "reason: through_junction"
        );
        // opened: 附圖 cannot be moved away while held
        let p = d.path().join("p");
        let seat = p.join("seat");
        std::fs::create_dir_all(&seat).unwrap();
        let into = AttachDir::open(&seat).unwrap();
        assert!(
            std::fs::rename(seat.join(ATTACH_DIR), d.path().join("moved")).is_err(),
            "reason: held_folder_moved"
        );
        // nor any folder above it (measured on andywin 12-08: access denied), so no junction can
        // be put on the way; the picture lands in the folder opened
        assert!(
            std::fs::rename(&p, d.path().join("p-moved")).is_err(),
            "reason: held_ancestor_moved"
        );
        let name = "md_0123456789abcdef.png";
        into.write_new(name, &png(1)).unwrap();
        assert_eq!(into.read(name).unwrap(), png(1));
        assert_eq!(
            std::fs::read(seat.join(ATTACH_DIR).join(name)).unwrap(),
            png(1)
        );
        assert!(
            empty(&away.join("seat").join(ATTACH_DIR)),
            "reason: through_junction"
        );
    }

    /// afb95 REVIEW-pr965-e866a3fcf4 L1 (Windows): a junction already on the way is not held, so
    /// a seat can point it elsewhere without renaming anything; the final-path checks catch it,
    /// before 附圖 is opened (open) and after (each file).
    #[cfg(windows)]
    #[test]
    fn on_windows_a_junction_above_pointed_elsewhere_is_caught_by_the_final_path() {
        let d = tempfile::tempdir().unwrap();
        let p0 = d.path().join("p0");
        let q = d.path().join("q");
        std::fs::create_dir_all(p0.join("seat")).unwrap();
        std::fs::create_dir_all(q.join("seat").join(ATTACH_DIR)).unwrap();
        let (p0_abs, q_abs) = (
            std::fs::canonicalize(&p0).unwrap(),
            std::fs::canonicalize(&q).unwrap(),
        );
        let p = d.path().join("p");
        aib_sys::winlink::junction(&p, &p0_abs).unwrap();
        let seat = p.join("seat");
        let repoint = || {
            std::fs::remove_dir(&p).unwrap();
            aib_sys::winlink::junction(&p, &q_abs).unwrap();
        };
        let name = "md_0123456789abcdef.png";
        let into_q = q.join("seat").join(ATTACH_DIR);
        // pointed elsewhere after 附圖 was opened: each file is checked
        let into = AttachDir::open(&seat).unwrap();
        repoint();
        assert!(
            into.write_new(name, &png(1)).is_err(),
            "reason: is_mine_not_checked"
        );
        assert_eq!(
            std::fs::read_dir(&into_q).unwrap().count(),
            0,
            "reason: through_junction"
        );
        assert!(!p0.join("seat").join(ATTACH_DIR).join(name).exists());
        std::fs::write(into_q.join(name), png(1)).unwrap();
        assert!(into.read(name).is_err(), "reason: read_not_checked");
        std::fs::remove_file(into_q.join(name)).unwrap();
        drop(into);
        // pointed elsewhere while it is opened (the seat's folder held, 附圖 not yet): refused
        std::fs::remove_dir(&p).unwrap();
        aib_sys::winlink::junction(&p, &p0_abs).unwrap();
        assert!(
            AttachDir::open_then(&seat, repoint).is_err(),
            "reason: open_not_checked"
        );
        assert_eq!(
            std::fs::read_dir(&into_q).unwrap().count(),
            0,
            "reason: through_junction"
        );
    }

    /// aeb5c REVIEW-pr965 M1: a seat swapping its 附圖 for a link over and over while pictures
    /// are handed to it never gets one written through the link (by path, 273 of 3000 were). A
    /// race: knife MD39 bites the one swap made between open and write instead, every time.
    #[cfg(unix)]
    #[test]
    fn a_seat_swapping_its_folder_for_a_link_never_gets_a_picture_written_through() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let d = tempfile::tempdir().unwrap();
        let media = d.path().join("media");
        let (id, _) = put(&media, &png(2), None).unwrap();
        let seat = d.path().join("seat");
        std::fs::create_dir(&seat).unwrap();
        let away = d.path().join("away");
        std::fs::create_dir(&away).unwrap();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let swapper = {
            let (seat, away, stop) = (seat.clone(), away.clone(), stop.clone());
            std::thread::spawn(move || {
                let (at, kept) = (seat.join(ATTACH_DIR), seat.join("kept"));
                while !stop.load(Ordering::Relaxed) {
                    if std::fs::rename(&at, &kept).is_ok() {
                        let _ = std::os::unix::fs::symlink(&away, &at);
                        let _ = std::fs::remove_file(&at);
                        // aibd made a new 附圖 while it was away: that one goes
                        if std::fs::rename(&kept, &at).is_err() {
                            let _ = std::fs::remove_dir_all(&at);
                            let _ = std::fs::rename(&kept, &at);
                        }
                    }
                }
            })
        };
        for _ in 0..1000 {
            let _ = attach(&media, &seat, std::slice::from_ref(&id));
            // each round a fresh file name to create
            let _ = std::fs::remove_file(seat.join(ATTACH_DIR).join(format!("{id}.png")));
            let _ = std::fs::remove_file(seat.join("kept").join(format!("{id}.png")));
        }
        stop.store(true, Ordering::Relaxed);
        swapper.join().unwrap();
        let through: Vec<_> = std::fs::read_dir(&away)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert!(through.is_empty(), "reason: written_through {through:?}");
    }

    #[test]
    fn the_paths_go_one_a_line_under_the_words() {
        let p = [
            PathBuf::from("/s/附圖/a.png"),
            PathBuf::from("/s/附圖/b.gif"),
        ];
        assert_eq!(
            with_pictures("看", &p),
            "看\n\n[附圖]\n/s/附圖/a.png\n/s/附圖/b.gif"
        );
    }
}
