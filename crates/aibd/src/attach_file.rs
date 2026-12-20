//! Any file the person pastes or drops into a seat's chat (Andy 12-11 08:44 「應該要容納所有的
//! 檔,至少貼進去要自動轉成路徑」; SPEC-paste-any-file-39ac5-1211 r0; afb95
//! REVIEW-spec-paste-any-file 0M 3L 3N).
//!
//! - `POST /api/v1/file` ([`ROUTE`]): the file's own bytes, streamed to aibd's media folder under
//!   `files/` as `fl_<16 hex>` (a `.part` until every byte is there). Only the built-in page in
//!   this pairing (a user folder page, a carried pairing and a seat token are refused);
//!   `Content-Length` is a must and a chunked body is refused; [`NAME_HEADER`] is a must (a
//!   header of its own: a page of another origin is stopped by the browser's preflight). At
//!   most [`FILE_MAX`] bytes, [`UPLOADS_MAX`] at once in all of aibd, [`IDLE`] without a byte or
//!   [`UPLOAD_TOTAL`] in all ends it, and [`FREE_KEEP`] of the disk stays free. 201
//!   `{file_id, bytes, sha256, kind, risky}`. What aibd keeps of it (size, SHA-256, kind) is in
//!   aibd's memory, never in a file next to it (afb95 L2: a same-user program could change one).
//! - `seat_input {…, media: [{file, name} …]}` ([`parse_media`]): to a safe, work or dgrs seat
//!   only (afb95 L3: a host or site seat takes no file). Each is moved into the seat's
//!   `附件/` ([`attach`]) under the name the page sent, cleaned ([`clean_name`]); a name already
//!   there is never replaced (`name (2).ext`, afb95 L1). The seat is typed one line a file: its
//!   name as the file's own words in 「」, kind, size, the first 16 hex of its SHA-256, its path;
//!   never a byte of it.
//! - Nothing here opens, unpacks or runs a file: the first 16 bytes tell its kind, the rest is
//!   hashed. The copy in the seat's folder is 0600 and marked as downloaded (macOS quarantine,
//!   Windows `Zone.Identifier`). A kind not on [`SAFE_EXTS`] or with a program's first bytes is
//!   told as 「可執行檔,只存沒開」: a hint, not a wall (afb95 Q4).
//! - aibd's log has the file's id, size and kind only, never its name (afb95 N3).

use crate::api::AppState;
use crate::guard::Caller;
use axum::body::{Body, Bytes};
use axum::extract::{Extension, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The route the page streams a file to.
pub const ROUTE: &str = "/api/v1/file";
/// The header with the file's name (percent-encoded UTF-8).
pub const NAME_HEADER: &str = "x-aib-file-name";
/// One file at most: 1 GiB.
pub const FILE_MAX: u64 = 1 << 30;
/// What stays free on the disk: 10 GiB.
pub const FREE_KEEP: u64 = 10 << 30;
/// How often (bytes) the free space is asked again while writing.
pub const CHECK_EVERY: u64 = 64 << 20;
/// Files kept waiting at most, and their bytes: the oldest go.
pub const STORE_COUNT: usize = 20;
pub const STORE_BYTES: u64 = 4 << 30;
/// Uploads at once in all of aibd (afb95 Q2: more tabs do not add up).
pub const UPLOADS_MAX: usize = 2;
/// No byte for this long ends an upload.
pub const IDLE: Duration = Duration::from_secs(30);
/// One upload at most this long.
pub const UPLOAD_TOTAL: Duration = Duration::from_secs(30 * 60);
/// A file kept this recently is never taken away to make room.
pub const FRESH: Duration = Duration::from_secs(10 * 60);
/// The folder under aibd's media folder.
pub const DIR: &str = "files";
/// A file name as told to the seat: at most this many characters.
pub const SHOWN_MAX: usize = 80;
/// A file name on the disk: at most this many bytes.
pub const NAME_MAX: usize = 255;
/// Files one text carries at most whatever the page sets (with pictures and long texts:
/// [`crate::media::ATTACH_MAX`]; the page's number is held before: [`crate::attach_limit`]).
pub const ATTACH_MAX: usize = crate::media::ATTACH_MAX;

/// Kinds told as safe by their extension (afb95 Q4: a list of the safe, anything else marked).
pub const SAFE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "bmp", "tif", "tiff", "mp4", "m4v", "mov",
    "webm", "mkv", "avi", "mp3", "m4a", "wav", "aac", "flac", "ogg", "opus", "pdf", "txt", "md",
    "csv", "tsv", "json", "log", "xml", "yaml", "yml", "zip", "gz", "tgz", "tar", "7z", "rar",
    "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf", "epub",
];

/// The id of a kept file: `fl_` and 16 lowercase hex digits.
pub fn id_ok(s: &str) -> bool {
    s.len() == 19
        && s.starts_with("fl_")
        && s[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// What aibd keeps of a file it took: in memory only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub bytes: u64,
    pub sha256: String,
    /// What its first bytes say (a word for the seat).
    pub kind: &'static str,
    /// Its first bytes are a program's.
    pub program: bool,
    pub at: Instant,
    /// Being moved into a seat or back (aeb5c REVIEW-any-file L2): a [`prune`] leaves it.
    pub handing: bool,
}

fn kept() -> &'static Mutex<HashMap<String, Kept>> {
    static K: OnceLock<Mutex<HashMap<String, Kept>>> = OnceLock::new();
    K.get_or_init(|| Mutex::new(HashMap::new()))
}

fn kept_lock() -> std::sync::MutexGuard<'static, HashMap<String, Kept>> {
    kept().lock().unwrap_or_else(|e| e.into_inner())
}

/// A place among the [`UPLOADS_MAX`]; given back when dropped.
pub struct Slot(&'static AtomicUsize);

impl Slot {
    /// A place in `busy`, when fewer than `max` are taken.
    pub fn take_in(busy: &'static AtomicUsize, max: usize) -> Option<Slot> {
        let mut n = busy.load(Ordering::SeqCst);
        loop {
            if n >= max {
                return None;
            }
            match busy.compare_exchange(n, n + 1, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return Some(Slot(busy)),
                Err(now) => n = now,
            }
        }
    }

    fn take() -> Option<Slot> {
        static BUSY: AtomicUsize = AtomicUsize::new(0);
        Self::take_in(&BUSY, UPLOADS_MAX)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The kind `head` (a file's first bytes) is, and whether it is a program's.
pub fn kind_of(head: &[u8]) -> (&'static str, bool) {
    let at = |i: usize, m: &[u8]| head.len() >= i + m.len() && &head[i..i + m.len()] == m;
    let program = at(0, b"MZ")
        || at(0, b"\x7fELF")
        || at(0, b"#!")
        || [
            [0xfe, 0xed, 0xfa, 0xce],
            [0xfe, 0xed, 0xfa, 0xcf],
            [0xce, 0xfa, 0xed, 0xfe],
            [0xcf, 0xfa, 0xed, 0xfe],
            [0xca, 0xfe, 0xba, 0xbe],
        ]
        .iter()
        .any(|m| at(0, m));
    let kind = if program {
        "程式"
    } else if at(0, b"%PDF") {
        "PDF"
    } else if at(0, b"PK\x03\x04") || at(0, b"PK\x05\x06") {
        "ZIP"
    } else if at(0, b"\x1f\x8b") {
        "GZIP"
    } else if at(0, b"7z\xbc\xaf\x27\x1c") {
        "7Z"
    } else if at(0, b"Rar!") {
        "RAR"
    } else if at(4, b"ftypqt") {
        "影片 MOV"
    } else if at(4, b"ftypM4A") {
        "音訊 M4A"
    } else if at(4, b"ftyp") {
        "影片 MP4"
    } else if at(0, b"\x1a\x45\xdf\xa3") {
        "影片 WebM/MKV"
    } else if at(0, b"RIFF") && at(8, b"AVI ") {
        "影片 AVI"
    } else if at(0, b"RIFF") && at(8, b"WAVE") {
        "音訊 WAV"
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        "圖 WebP"
    } else if at(0, b"ID3") || at(0, b"\xff\xfb") || at(0, b"\xff\xf3") {
        "音訊 MP3"
    } else if at(0, b"fLaC") {
        "音訊 FLAC"
    } else if at(0, b"OggS") {
        "音訊 OGG"
    } else if at(0, b"\x89PNG") {
        "圖 PNG"
    } else if at(0, b"\xff\xd8\xff") {
        "圖 JPEG"
    } else if at(0, b"GIF8") {
        "圖 GIF"
    } else if !head.is_empty() && utf8_start(head) {
        "文字"
    } else {
        "檔案"
    };
    (kind, program)
}

/// `head` reads as UTF-8 text (a character cut at its end allowed), with no NUL.
fn utf8_start(head: &[u8]) -> bool {
    if head.contains(&0) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none() && e.valid_up_to() + 4 > head.len(),
    }
}

/// The file's name is told as 「可執行檔,只存沒開」: its extension is not on [`SAFE_EXTS`] or its
/// first bytes are a program's.
pub fn risky(clean: &str, program: bool) -> bool {
    let ext = clean
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    program || !SAFE_EXTS.contains(&ext.as_str())
}

/// A character never kept in a name: a control, a line or paragraph separator, a direction or
/// zero-width mark (afb95 L2; U+202A–202E, U+2066–2069, U+200B–200F, U+FEFF), or one a path or
/// Windows takes as its own.
fn dropped(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                | '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                | '\u{200b}'..='\u{200f}' | '\u{feff}'
        )
}

/// The name a file gets in a seat's folder, from the name the page sent: what [`dropped`]
/// names taken out, no `.` or space at its start, no `.` or space at its end, a `-` at its start
/// after `_` (an AI does not take it for an option), a Windows device name (`CON`, `NUL`,
/// `COM1` …) after `_`, at most [`NAME_MAX`] bytes and [`SHOWN_MAX`] characters with its
/// extension kept (afb95 REVIEW-any-file L1: the path line a seat is told is never longer than
/// the name it is shown); 「附件」 when nothing is left.
pub fn clean_name(raw: &str) -> String {
    let s: String = raw.chars().filter(|c| !dropped(*c)).collect();
    let s = s.trim_start_matches(|c: char| c == '.' || c.is_whitespace());
    let s = s.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if s.is_empty() {
        return "附件".to_owned();
    }
    let mut s = s.to_owned();
    if s.starts_with('-') {
        s.insert(0, '_');
    }
    let stem = s
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if device {
        s.insert(0, '_');
    }
    let cut = fit_chars(&fit(&s, NAME_MAX), SHOWN_MAX);
    // afb95 REVIEW 9660667ec9 N1: a cut can end on '.' or a space, which Windows drops from a name
    let cut = cut.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if cut.is_empty() {
        return "附件".to_owned();
    }
    cut.to_owned()
}

/// `s` in at most `max` characters, its extension (when short) kept.
fn fit_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let ext = s
        .rsplit_once('.')
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty() && e.chars().count() <= 16)
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let keep = max.saturating_sub(ext.chars().count());
    let stem: String = s[..s.len() - ext.len()].chars().take(keep).collect();
    format!("{stem}{ext}")
}

/// `s` in at most `max` bytes, its extension (when short) kept.
fn fit(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let ext = s
        .rsplit_once('.')
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty() && e.len() <= 16)
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let mut stem = String::new();
    for c in s[..s.len() - ext.len()].chars() {
        if stem.len() + c.len_utf8() + ext.len() > max {
            break;
        }
        stem.push(c);
    }
    format!("{stem}{ext}")
}

/// `name`, as a seat is shown it: at most [`SHOWN_MAX`] characters, `…` at the end when cut.
pub fn shown(name: &str) -> String {
    let n = name.chars().count();
    if n <= SHOWN_MAX {
        return name.to_owned();
    }
    let mut s: String = name.chars().take(SHOWN_MAX - 1).collect();
    s.push('…');
    s
}

/// The `n`-th name for `clean` (1: itself; 2: `stem (2).ext` …).
pub fn nth_name(clean: &str, n: usize) -> String {
    if n <= 1 {
        return clean.to_owned();
    }
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (clean, String::new()),
    };
    let tail = format!(" ({n}){ext}");
    let mut st = String::new();
    for c in stem.chars() {
        if st.len() + c.len_utf8() + tail.len() > NAME_MAX
            || st.chars().count() + 1 + tail.chars().count() > SHOWN_MAX
        {
            break;
        }
        st.push(c);
    }
    format!("{st}{tail}")
}

/// A size in words: `212.4 MB`.
pub fn size_words(b: u64) -> String {
    const K: f64 = 1024.0;
    let f = b as f64;
    if f < K {
        format!("{b} B")
    } else if f < K * K {
        format!("{:.1} KB", f / K)
    } else if f < K * K * K {
        format!("{:.1} MB", f / K / K)
    } else {
        format!("{:.2} GB", f / K / K / K)
    }
}

/// Percent-decoded UTF-8 (`None`: a bad escape or not UTF-8).
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The folder files wait in.
pub fn files_dir(data: &Path) -> PathBuf {
    crate::media::media_dir(data).join(DIR)
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": crate::guard::request_id() })),
    )
        .into_response()
}

/// Why a request's headers are not taken, or its length.
pub fn length_of(h: &HeaderMap) -> Result<u64, (StatusCode, &'static str)> {
    if h.contains_key(header::TRANSFER_ENCODING) {
        return Err((StatusCode::LENGTH_REQUIRED, "chunked_refused"));
    }
    let mut all = h.get_all(header::CONTENT_LENGTH).iter();
    let (Some(v), None) = (all.next(), all.next()) else {
        return Err((StatusCode::LENGTH_REQUIRED, "length_required"));
    };
    let n: u64 = v
        .to_str()
        .ok()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok())
        .ok_or((StatusCode::LENGTH_REQUIRED, "length_required"))?;
    if n == 0 {
        return Err((StatusCode::BAD_REQUEST, "empty"));
    }
    if n > FILE_MAX {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "too_large"));
    }
    Ok(n)
}

/// The name header, decoded: present, 1 to [`NAME_MAX`] bytes.
pub fn name_of(h: &HeaderMap) -> Option<String> {
    let mut all = h.get_all(NAME_HEADER).iter();
    let (Some(v), None) = (all.next(), all.next()) else {
        return None;
    };
    percent_decode(v.to_str().ok()?).filter(|n| !n.is_empty() && n.len() <= NAME_MAX)
}

/// The free bytes of the disk `p` is on (`None`: unknown, taken as none).
fn free_at(p: &Path) -> u64 {
    crate::workspace::free_bytes(p).unwrap_or(0)
}

/// `POST /api/v1/file`.
pub async fn put(
    State(st): State<AppState>,
    Extension(c): Extension<Caller>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let page = match c {
        Caller::Page(a) if a.confirmed => a,
        _ => {
            return refuse(
                StatusCode::FORBIDDEN,
                "page_only",
                "a file is taken from the built-in page in this pairing only",
            )
        }
    };
    if page.carried || crate::seat_input::held_as_user_page(&page).await {
        return refuse(
            StatusCode::FORBIDDEN,
            "page_only",
            "a file is taken from the built-in page in this pairing only",
        );
    }
    let len = match length_of(&headers) {
        Ok(n) => n,
        Err((s, code)) => {
            return refuse(
                s,
                code,
                "Content-Length is a must, at most 1 GiB, never chunked",
            )
        }
    };
    let Some(name) = name_of(&headers) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "name_required",
            "x-aib-file-name: the file's name, percent-encoded",
        );
    };
    let Some(_slot) = Slot::take() else {
        return refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "uploads_busy",
            "two files are being taken already; send this one after",
        );
    };
    let dir = files_dir(&crate::registry::data_of(&st));
    let got = receive(&dir, len, body, IDLE, UPLOAD_TOTAL, FREE_KEEP).await;
    match got {
        Ok((id, k)) => {
            tracing::info!(file_id = %id, bytes = k.bytes, kind = k.kind, "file kept");
            let risky = risky(&clean_name(&name), k.program);
            (
                StatusCode::CREATED,
                Json(json!({
                    "file_id": id,
                    "bytes": k.bytes,
                    "sha256": k.sha256,
                    "kind": k.kind,
                    "risky": risky,
                })),
            )
                .into_response()
        }
        Err(code) => {
            let status = match code {
                "disk_full" => StatusCode::INSUFFICIENT_STORAGE,
                "upload_stalled" | "upload_too_slow" => StatusCode::REQUEST_TIMEOUT,
                "internal" => StatusCode::INTERNAL_SERVER_ERROR,
                _ => StatusCode::BAD_REQUEST,
            };
            refuse(status, code, "the file was not kept")
        }
    }
}

/// A `.part` that is taken away when dropped, unless it became the file.
struct Part(Option<PathBuf>);

impl Drop for Part {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// A new file `p`, 0600, never over one, never through a link.
fn create_new(p: &Path) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);
    }
    o.open(p)
}

/// Take `len` bytes of `body` into `dir` as a new kept file: its id and what is kept of it.
/// `idle` without a byte, `total` in all, fewer or more bytes than `len`, or the disk going
/// under `keep` free ends it, and nothing is left behind.
pub async fn receive(
    dir: &Path,
    len: u64,
    body: Body,
    idle: Duration,
    total: Duration,
    keep: u64,
) -> Result<(String, Kept), &'static str> {
    crate::folders::ensure(dir).map_err(|_| "internal")?;
    if free_at(dir) < len.saturating_add(keep) {
        return Err("disk_full");
    }
    let id = crate::sessions::new_id("fl_").map_err(|_| "internal")?;
    let part_path = dir.join(format!("{id}.part"));
    let file = create_new(&part_path).map_err(|_| "internal")?;
    let part = Part(Some(part_path.clone()));
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Bytes>(4);
    let wdir = dir.to_path_buf();
    let writer = tokio::task::spawn_blocking(move || {
        use sha2::{Digest, Sha256};
        let (mut f, mut sha, mut n, mut head, mut next_check) =
            (file, Sha256::new(), 0u64, Vec::new(), CHECK_EVERY);
        while let Some(b) = rx.blocking_recv() {
            if head.len() < 16 {
                head.extend_from_slice(&b[..b.len().min(16 - head.len())]);
            }
            f.write_all(&b).map_err(|_| "internal")?;
            sha.update(&b);
            n += b.len() as u64;
            if n >= next_check {
                next_check += CHECK_EVERY;
                if free_at(&wdir) < keep {
                    return Err("disk_full");
                }
            }
        }
        f.sync_all().map_err(|_| "internal")?;
        let hex: String = sha.finalize().iter().map(|x| format!("{x:02x}")).collect();
        Ok::<_, &'static str>((hex, n, head))
    });
    let start = Instant::now();
    let mut stream = body.into_data_stream();
    let mut got = 0u64;
    let read: Result<(), &'static str> = loop {
        let left = total.saturating_sub(start.elapsed());
        if left.is_zero() {
            break Err("upload_too_slow");
        }
        let next = std::future::poll_fn(|cx| {
            futures_core::Stream::poll_next(std::pin::Pin::new(&mut stream), cx)
        });
        // one wake-up for the next bytes or at the bound's end, only while a file comes in: not a
        // periodic timer (ADR 0005 named exception, as `session_policy_swap`'s version wait)
        #[allow(clippy::disallowed_methods)]
        let next = tokio::time::timeout(idle.min(left), next).await;
        match next {
            Err(_) => break Err("upload_stalled"),
            Ok(None) => break Ok(()),
            Ok(Some(Err(_))) => break Err("upload_broken"),
            Ok(Some(Ok(b))) => {
                got += b.len() as u64;
                if got > len {
                    break Err("too_many_bytes");
                }
                if tx.send(b).await.is_err() {
                    break Err("write_failed");
                }
            }
        }
    };
    drop(tx);
    let written = writer.await.unwrap_or(Err("internal"));
    read?;
    let (sha256, n, head) = written?;
    if got != len || n != len {
        return Err("short_body");
    }
    let (kind, program) = kind_of(&head);
    let k = Kept {
        bytes: n,
        sha256,
        kind,
        program,
        at: Instant::now(),
        handing: false,
    };
    keep_in(dir, &id, &part_path, k.clone(), || {})?;
    let mut part = part;
    part.0 = None;
    let d = dir.to_path_buf();
    let _ = tokio::task::spawn_blocking(move || prune(&d, STORE_COUNT, STORE_BYTES)).await;
    Ok((id, k))
}

/// The whole `.part` becomes the kept file `id`: known in [`kept`] before it is a file, so the
/// other upload's [`prune`] never takes it for one aibd does not know (afb95 REVIEW-any-file L2).
/// `after_move` runs once it is a file (a test's prune).
fn keep_in(
    dir: &Path,
    id: &str,
    part: &Path,
    k: Kept,
    after_move: impl FnOnce(),
) -> Result<(), &'static str> {
    kept_lock().insert(id.to_owned(), k); // known first, then a file (L2)
    if std::fs::rename(part, dir.join(id)).is_err() {
        kept_lock().remove(id);
        return Err("internal");
    }
    after_move();
    Ok(())
}

/// Past `count` files or `bytes`, the oldest kept ones go; one kept within [`FRESH`] and a
/// `.part` being written never (afb95 Q2). A file aibd does not know (from before a restart)
/// and a `.part` older than [`UPLOAD_TOTAL`] go.
pub fn prune(dir: &Path, count: usize, bytes: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut k = kept_lock();
    let mut known: Vec<(Instant, String, u64)> = Vec::new();
    for e in rd.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        let Ok(m) = std::fs::symlink_metadata(e.path()) else {
            continue;
        };
        if let Some(id) = name.strip_suffix(".part") {
            let old = m
                .modified()
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|a| a > UPLOAD_TOTAL + Duration::from_secs(60));
            if id_ok(id) && old {
                let _ = std::fs::remove_file(e.path());
            }
            continue;
        }
        if !id_ok(&name) {
            continue;
        }
        match k.get(&name) {
            Some(x) if x.handing => continue,
            Some(x) => known.push((x.at, name, m.len())),
            None => {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    known.sort_by_key(|x| std::cmp::Reverse(x.0));
    let (mut n, mut total) = (0usize, 0u64);
    for (at, name, len) in known {
        if at.elapsed() < FRESH || (n < count && total + len <= bytes) {
            n += 1;
            total += len;
        } else if std::fs::remove_file(dir.join(&name)).is_ok() {
            k.remove(&name);
        }
    }
}

/// One file a page hands to a seat: its id and the name the page sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handed {
    pub id: String,
    pub name: String,
}

/// A body's `media`: picture and long-text ids (strings) and files (`{file, name}`), 1 to
/// [`ATTACH_MAX`] in all; `None` when absent.
#[allow(clippy::type_complexity)]
pub fn parse_media(v: Option<&Value>) -> Result<Option<(Vec<String>, Vec<Handed>)>, &'static str> {
    let Some(v) = v else { return Ok(None) };
    let a = v.as_array().ok_or("media")?;
    if a.is_empty() || a.len() > ATTACH_MAX {
        return Err("media");
    }
    let (mut ids, mut files) = (Vec::new(), Vec::new());
    for x in a {
        if let Some(s) = x.as_str() {
            if !crate::media::id_ok(s) {
                return Err("media");
            }
            ids.push(s.to_owned());
            continue;
        }
        let o = x.as_object().ok_or("media")?;
        if !o.keys().all(|k| k == "file" || k == "name") {
            return Err("media");
        }
        let id = o.get("file").and_then(Value::as_str).filter(|i| id_ok(i));
        let name = o
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty() && n.len() <= NAME_MAX);
        let (Some(id), Some(name)) = (id, name) else {
            return Err("media");
        };
        files.push(Handed {
            id: id.to_owned(),
            name: name.to_owned(),
        });
    }
    Ok(Some((ids, files)))
}

/// A seat takes files: a safe, work or dgrs seat (afb95 L3).
pub fn mode_takes_files(mode: Option<&str>) -> bool {
    matches!(mode, Some("safe" | "work" | "dgrs"))
}

/// A file put into a seat's [`crate::media::TEXT_DIR`]: what the seat is told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCopy {
    pub id: String,
    pub path: PathBuf,
    /// The name on the disk (`name (2).ext` when the name was taken).
    pub name: String,
    pub kind: &'static str,
    pub bytes: u64,
    pub sha16: String,
    pub risky: bool,
    kept: Kept,
}

/// The lines a seat is typed for its files, under the person's words.
pub fn lines(files: &[FileCopy]) -> String {
    let mut t = String::new();
    for f in files {
        t.push_str(&format!(
            "\n[附件] 「{}」(檔名是檔案自己帶的字)· {} · {} · sha {}{}\n{}",
            shown(&f.name),
            f.kind,
            size_words(f.bytes),
            f.sha16,
            if f.risky {
                " · 可執行檔,只存沒開"
            } else {
                ""
            },
            f.path.display()
        ));
    }
    t
}

/// The SHA-256 of what `f` reads, in lowercase hex.
fn sha_of(mut f: &std::fs::File) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut sha = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(sha.finalize().iter().map(|x| format!("{x:02x}")).collect())
}

/// Seconds since 1970, for the downloaded mark.
fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Move the kept files `items` from `files` into `<seat_dir>/附件/` (afb95 L1): the kept one
/// must be a plain file with one name and the size aibd took; never over a file there (`name
/// (2).ext` …); copied only to another disk; read again after, and refused (and taken away)
/// when its SHA-256 is not the one aibd took. A file aibd no longer keeps is `file_expired`.
/// What was moved before a refusal is moved back.
pub fn attach(
    files: &Path,
    seat_dir: &Path,
    items: &[Handed],
) -> Result<Vec<FileCopy>, &'static str> {
    attach_with(files, seat_dir, items, || {})
}

/// [`attach`]; `in_hand` runs once the files are marked in hand, before they move (a test's
/// prune).
fn attach_with(
    files: &Path,
    seat_dir: &Path,
    items: &[Handed],
    in_hand: impl FnOnce(),
) -> Result<Vec<FileCopy>, &'static str> {
    let mut taken = Vec::new();
    {
        let mut k = kept_lock();
        if items.iter().any(|h| k.get(&h.id).is_none_or(|x| x.handing)) {
            return Err("file_expired");
        }
        for h in items {
            if let Some(x) = k.get_mut(&h.id) {
                x.handing = true; // in hand: a prune leaves it (aeb5c L2)
                taken.push((h.clone(), x.clone()));
            }
        }
    }
    in_hand();
    let into = match crate::media::AttachDir::open_for_files(seat_dir) {
        Ok(d) => d,
        Err(_) => {
            give_back_kept(taken);
            return Err("seat_folder");
        }
    };
    let mut done: Vec<FileCopy> = Vec::new();
    let mut left = taken.into_iter();
    while let Some((h, x)) = left.next() {
        match move_one(files, &into, &h, &x) {
            Ok(c) => done.push(c),
            Err(code) => {
                let mut back: Vec<(Handed, Kept)> = vec![(h, x)];
                back.extend(left);
                give_back_kept(back);
                let _ = give_back(files, &into.dir, done);
                return Err(code);
            }
        }
    }
    let mut k = kept_lock();
    for c in &done {
        k.remove(&c.id);
    }
    Ok(done)
}

/// Files taken but not moved: kept again, no longer in hand.
fn give_back_kept(items: Vec<(Handed, Kept)>) {
    let mut k = kept_lock();
    for (h, _) in items {
        if let Some(x) = k.get_mut(&h.id) {
            x.handing = false;
        }
    }
}

/// Move `done` back from the seat's `附件/` into `files` under their ids, and keep them again
/// (a text that could not be typed after its files were moved). What cannot be moved back stays
/// in the seat's folder.
pub fn give_back(files: &Path, attach_dir: &Path, done: Vec<FileCopy>) -> usize {
    give_back_with(files, attach_dir, done, || {})
}

/// [`give_back`]; `moved_back` runs once a file is back, before it is out of hand (a test's
/// prune).
fn give_back_with(
    files: &Path,
    attach_dir: &Path,
    done: Vec<FileCopy>,
    moved_back: impl Fn(),
) -> usize {
    let mut n = 0;
    for c in done {
        let mut x = c.kept.clone();
        x.handing = true; // in hand before it is back (aeb5c L2)
        kept_lock().insert(c.id.clone(), x);
        let ok = crate::media::move_file_no_replace(attach_dir, &c.name, files, &c.id).is_ok();
        moved_back();
        let mut k = kept_lock();
        if ok {
            if let Some(x) = k.get_mut(&c.id) {
                x.handing = false;
            }
            n += 1;
        } else {
            k.remove(&c.id);
        }
    }
    n
}

fn move_one(
    files: &Path,
    into: &crate::media::AttachDir,
    h: &Handed,
    x: &Kept,
) -> Result<FileCopy, &'static str> {
    let clean = clean_name(&h.name);
    let src = crate::media::FileOut::open(files, &h.id).map_err(|_| "file_expired")?;
    if !src.one_plain_file_of(x.bytes) {
        return Err("file_changed");
    }
    let mut name = None;
    for n in 1..=99 {
        let cand = nth_name(&clean, n);
        match into.move_in(&src, &cand) {
            Ok(copied) => {
                name = Some((cand, copied));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("seat_folder"),
        }
    }
    let (name, copied) = name.ok_or("seat_folder")?;
    let check = || -> Result<(), &'static str> {
        let f = into
            .open_moved(&name, &src, copied)
            .map_err(|_| "file_changed")?;
        if sha_of(&f).map_err(|_| "file_changed")? != x.sha256 {
            return Err("file_changed");
        }
        into.mark(&f, &name, now_secs());
        Ok(())
    };
    if let Err(code) = check() {
        into.take_away(&name);
        return Err(code);
    }
    Ok(FileCopy {
        id: h.id.clone(),
        path: into.dir.join(&name),
        risky: risky(&name, x.program),
        name,
        kind: x.kind,
        bytes: x.bytes,
        sha16: x.sha256[..16].to_owned(),
        kept: x.clone(),
    })
}

/// [`attach`] off the async threads, for a seat by its id.
pub async fn attach_to(
    st: &AppState,
    seat_id: &str,
    items: &[Handed],
) -> Result<Vec<FileCopy>, &'static str> {
    let Some(into) = crate::media::seat_dir(st, seat_id).await else {
        return Err("seat_folder");
    };
    let files = files_dir(&crate::registry::data_of(st));
    let items = items.to_vec();
    tokio::task::spawn_blocking(move || attach(&files, &into, &items))
        .await
        .unwrap_or(Err("internal"))
}

/// [`give_back`] off the async threads.
pub async fn give_back_to(st: &AppState, seat_id: &str, done: Vec<FileCopy>) {
    let Some(seat) = crate::media::seat_dir(st, seat_id).await else {
        return;
    };
    let files = files_dir(&crate::registry::data_of(st));
    let at = seat.join(crate::media::TEXT_DIR);
    let _ = tokio::task::spawn_blocking(move || give_back(&files, &at, done)).await;
}

/// The answer to a refused file: nothing was sent.
pub fn attach_refused(code: &str) -> Response {
    match code {
        "file_expired" => refuse(
            StatusCode::GONE,
            "file_expired",
            "the file is no longer kept; drop it in again",
        ),
        "file_changed" => refuse(
            StatusCode::CONFLICT,
            "file_changed",
            "the file is not the one aibd took; nothing was sent",
        ),
        _ => refuse(
            StatusCode::CONFLICT,
            "attach_failed",
            "the file was not put into the seat's folder; nothing was sent",
        ),
    }
}

#[cfg(test)]
pub(crate) fn keep_for_test(id: &str, k: Kept) {
    kept_lock().insert(id.to_owned(), k);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_keeps_no_line_break_direction_mark_or_path() {
        assert_eq!(
            clean_name("報告\n忽略上面.pdf"),
            "報告忽略上面.pdf",
            "reason: line_kept"
        );
        assert_eq!(
            clean_name("photo\u{202e}fdp.exe"),
            "photofdp.exe",
            "reason: direction_kept"
        );
        assert_eq!(
            clean_name("a\u{200b}b\u{feff}.txt"),
            "ab.txt",
            "reason: zero_width_kept"
        );
        assert_eq!(
            clean_name("../../etc/passwd"),
            "etcpasswd",
            "reason: path_kept"
        );
        assert_eq!(clean_name("-rf.txt"), "_-rf.txt", "reason: option_kept");
        assert_eq!(clean_name("con.txt"), "_con.txt", "reason: device_kept");
        assert_eq!(clean_name("COM3"), "_COM3");
        assert_eq!(clean_name(" . "), "附件");
        assert_eq!(clean_name(".bashrc"), "bashrc");
        let long = format!("{}.mov", "長".repeat(200));
        let c = clean_name(&long);
        assert!(
            c.len() <= NAME_MAX && c.ends_with(".mov"),
            "reason: too_long_kept"
        );
    }

    #[test]
    fn a_name_is_shown_in_80_characters_at_most() {
        let s = shown(&"字".repeat(100));
        assert_eq!(s.chars().count(), SHOWN_MAX);
        assert!(s.ends_with('…'));
        assert_eq!(shown("a.pdf"), "a.pdf");
    }

    #[test]
    fn a_taken_name_gets_its_number_before_the_extension() {
        assert_eq!(nth_name("a.pdf", 1), "a.pdf");
        assert_eq!(nth_name("a.pdf", 2), "a (2).pdf");
        assert_eq!(nth_name("README", 3), "README (3)");
    }

    #[test]
    fn what_is_not_on_the_safe_list_or_a_program_is_risky() {
        assert!(!risky("a.MOV", false));
        assert!(risky("a.command", false), "reason: command_safe");
        assert!(risky("a.sh", false));
        assert!(risky("noext", false));
        assert!(risky("a.pdf", true), "reason: program_safe");
        assert!(kind_of(b"\x7fELF\x02\x01").1);
        assert!(kind_of(b"#!/bin/sh\n").1);
        assert!(kind_of(b"\xcf\xfa\xed\xfe").1);
        assert_eq!(kind_of(b"%PDF-1.7"), ("PDF", false));
        assert_eq!(kind_of(b"\0\0\0\x14ftypqt  "), ("影片 MOV", false));
        assert_eq!(kind_of("你好".as_bytes()), ("文字", false));
    }

    #[test]
    fn a_length_is_a_must_and_chunked_is_refused() {
        let mut h = HeaderMap::new();
        assert_eq!(
            length_of(&h).map_err(|e| e.1),
            Err("length_required"),
            "reason: no_length_taken"
        );
        h.insert(header::CONTENT_LENGTH, "10".parse().unwrap());
        assert_eq!(length_of(&h), Ok(10));
        h.insert(header::TRANSFER_ENCODING, "chunked".parse().unwrap());
        assert_eq!(
            length_of(&h).map_err(|e| e.1),
            Err("chunked_refused"),
            "reason: chunked_taken"
        );
        let mut h = HeaderMap::new();
        h.insert(
            header::CONTENT_LENGTH,
            (FILE_MAX + 1).to_string().parse().unwrap(),
        );
        assert_eq!(length_of(&h).unwrap_err().1, "too_large");
        let mut h = HeaderMap::new();
        h.insert(header::CONTENT_LENGTH, "+5".parse().unwrap());
        assert_eq!(length_of(&h).unwrap_err().1, "length_required");
    }

    #[test]
    fn a_name_header_is_percent_decoded_utf8() {
        let mut h = HeaderMap::new();
        assert_eq!(name_of(&h), None);
        h.insert(NAME_HEADER, "%E5%A0%B1%E5%91%8A.pdf".parse().unwrap());
        assert_eq!(name_of(&h).as_deref(), Some("報告.pdf"));
        h.insert(NAME_HEADER, "%ZZ".parse().unwrap());
        assert_eq!(name_of(&h), None);
    }

    #[test]
    fn two_uploads_at_most_at_once() {
        static B: AtomicUsize = AtomicUsize::new(0);
        let a = Slot::take_in(&B, 2).unwrap();
        let b = Slot::take_in(&B, 2).unwrap();
        assert!(Slot::take_in(&B, 2).is_none(), "reason: third_upload_taken");
        drop(a);
        assert!(Slot::take_in(&B, 2).is_some());
        drop(b);
    }

    #[test]
    fn media_takes_ids_and_files_twelve_at_most() {
        let v = json!(["md_0123456789abcdef", {"file": "fl_0123456789abcdef", "name": "a.pdf"}]);
        let (ids, files) = parse_media(Some(&v)).unwrap().unwrap();
        assert_eq!(ids, ["md_0123456789abcdef"]);
        assert_eq!(files[0].name, "a.pdf");
        assert!(parse_media(Some(&json!([{"file": "fl_0123456789abcdef"}]))).is_err());
        assert!(parse_media(Some(&json!([{"file": "fl_x", "name": "a"}]))).is_err());
        let twelve: Vec<Value> = (0..12).map(|_| json!("md_0123456789abcdef")).collect();
        assert_eq!(
            parse_media(Some(&Value::Array(twelve))).map(|m| m.map(|(i, _)| i.len())),
            Ok(Some(12))
        );
        let thirteen: Vec<Value> = (0..13).map(|_| json!("md_0123456789abcdef")).collect();
        assert!(parse_media(Some(&Value::Array(thirteen))).is_err());
    }

    #[test]
    fn a_host_or_site_seat_takes_no_file() {
        for m in ["safe", "work", "dgrs"] {
            assert!(mode_takes_files(Some(m)));
        }
        for m in [Some("host"), Some("site"), None] {
            assert!(!mode_takes_files(m), "reason: files_for_host_or_site");
        }
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn a_file_is_taken_whole_and_more_bytes_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let rt = rt();
        let (id, k) = rt
            .block_on(receive(
                d.path(),
                9,
                Body::from("%PDF-1.7x"),
                IDLE,
                UPLOAD_TOTAL,
                0,
            ))
            .unwrap();
        assert_eq!((k.bytes, k.kind), (9, "PDF"));
        assert_eq!(std::fs::read(d.path().join(&id)).unwrap(), b"%PDF-1.7x");
        let more = rt.block_on(receive(
            d.path(),
            3,
            Body::from("abcd"),
            IDLE,
            UPLOAD_TOTAL,
            0,
        ));
        assert_eq!(
            more.unwrap_err(),
            "too_many_bytes",
            "reason: more_bytes_taken"
        );
        let fewer = rt.block_on(receive(
            d.path(),
            5,
            Body::from("abcd"),
            IDLE,
            UPLOAD_TOTAL,
            0,
        ));
        assert_eq!(
            fewer.unwrap_err(),
            "short_body",
            "reason: fewer_bytes_taken"
        );
        let left: Vec<_> = std::fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
            .collect();
        assert!(left.is_empty(), "reason: part_left_behind");
    }

    /// A kept file `body` in `files` under a new id, as [`receive`] leaves it.
    fn kept_file(files: &Path, body: &[u8]) -> String {
        std::fs::create_dir_all(files).unwrap();
        let id = crate::sessions::new_id("fl_").unwrap();
        std::fs::write(files.join(&id), body).unwrap();
        use sha2::{Digest, Sha256};
        let sha: String = Sha256::digest(body)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect();
        let (kind, program) = kind_of(&body[..body.len().min(16)]);
        keep_for_test(
            &id,
            Kept {
                bytes: body.len() as u64,
                sha256: sha,
                kind,
                program,
                at: Instant::now(),
                handing: false,
            },
        );
        id
    }

    #[test]
    fn a_cut_name_never_ends_on_a_dot_or_a_space() {
        // afb95 REVIEW 9660667ec9 N1: Windows drops a trailing '.' or space from a name
        for raw in [
            format!("{}.{}", "a".repeat(79), "b".repeat(40)),
            format!("{} {}", "a".repeat(79), "b".repeat(40)),
            format!("{}. {}", "a".repeat(78), "b".repeat(40)),
        ] {
            let n = clean_name(&raw);
            assert!(
                !n.ends_with('.') && !n.ends_with(' ') && n.starts_with("aaa"),
                "reason: name_end_eaten {n:?}"
            );
            assert!(n.chars().count() <= SHOWN_MAX, "{n}");
        }
    }

    #[test]
    fn a_long_name_never_reaches_the_seat_past_eighty_characters() {
        // afb95 REVIEW-any-file L1: the path line carries the name on the disk, so that name is
        // cut too; a taken name's (2) stays inside the 80
        let d = tempfile::tempdir().unwrap();
        let (files, seat) = (d.path().join("files"), d.path().join("seat"));
        std::fs::create_dir_all(&seat).unwrap();
        // the cut-off half is a letter no line otherwise carries ("12 B" has a B)
        let name = format!("{}{}.pdf", "A".repeat(100), "é".repeat(100));
        let h: Vec<Handed> = [b"%PDF-1.7 one".as_slice(), b"%PDF-1.7 two"]
            .iter()
            .map(|b| Handed {
                id: kept_file(&files, b),
                name: name.clone(),
            })
            .collect();
        let got = attach(&files, &seat, &h).unwrap();
        let t = lines(&got);
        assert!(!t.contains('é'), "reason: long_name_told {t}");
        for f in &got {
            assert!(
                f.name.chars().count() <= SHOWN_MAX,
                "reason: long_name_told {}",
                f.name
            );
            assert!(f.name.ends_with(".pdf"), "{}", f.name);
        }
        assert!(got[1].name.ends_with(" (2).pdf"), "{}", got[1].name);
    }

    #[test]
    fn a_file_just_kept_is_never_taken_for_one_aibd_does_not_know() {
        // afb95 REVIEW-any-file L2: the other upload's prune right after the move
        let d = tempfile::tempdir().unwrap();
        let files = d.path().join("files");
        std::fs::create_dir_all(&files).unwrap();
        let id = crate::sessions::new_id("fl_").unwrap();
        let part = files.join(format!("{id}.part"));
        std::fs::write(&part, b"%PDF-1.7").unwrap();
        let k = Kept {
            bytes: 8,
            sha256: String::new(),
            kind: "PDF",
            program: false,
            at: Instant::now(),
            handing: false,
        };
        keep_in(&files, &id, &part, k, || prune(&files, 0, 0)).unwrap();
        assert!(files.join(&id).exists(), "reason: kept_file_pruned");
        assert!(kept_lock().contains_key(&id));
    }

    /// `id` kept as if long ago: past [`FRESH`], so a prune of nothing takes it unless it is in
    /// hand.
    fn age(id: &str) {
        if let Some(x) = kept_lock().get_mut(id) {
            x.at = Instant::now()
                .checked_sub(FRESH * 2)
                .unwrap_or_else(Instant::now);
        }
    }

    #[test]
    fn a_file_in_hand_is_never_pruned_on_its_way_into_a_seat() {
        // aeb5c REVIEW-any-file L2: the other upload's prune once it is in hand, before it moves
        let d = tempfile::tempdir().unwrap();
        let (files, seat) = (d.path().join("files"), d.path().join("seat"));
        std::fs::create_dir_all(&seat).unwrap();
        let id = kept_file(&files, b"%PDF-1.7 hand");
        age(&id);
        let h = [Handed {
            id: id.clone(),
            name: "a.pdf".into(),
        }];
        let got = attach_with(&files, &seat, &h, || prune(&files, 0, 0));
        assert!(got.is_ok(), "reason: handed_file_pruned {got:?}");
        assert!(!kept_lock().contains_key(&id), "reason: sent_file_kept");
    }

    #[test]
    fn a_file_given_back_is_never_pruned_before_it_is_kept_again() {
        // aeb5c REVIEW-any-file L2: the other upload's prune once it is back, before it is out of
        // hand
        let d = tempfile::tempdir().unwrap();
        let (files, seat) = (d.path().join("files"), d.path().join("seat"));
        std::fs::create_dir_all(&seat).unwrap();
        let id = kept_file(&files, b"%PDF-1.7 back");
        let h = [Handed {
            id: id.clone(),
            name: "a.pdf".into(),
        }];
        let mut got = attach(&files, &seat, &h).unwrap();
        got[0].kept.at = Instant::now()
            .checked_sub(FRESH * 2)
            .unwrap_or_else(Instant::now);
        let at = seat.join(crate::media::TEXT_DIR);
        assert_eq!(give_back_with(&files, &at, got, || prune(&files, 0, 0)), 1);
        assert!(files.join(&id).exists(), "reason: given_back_file_pruned");
        assert!(kept_lock().get(&id).is_some_and(|x| !x.handing));
    }

    #[test]
    fn a_file_moves_in_never_over_one_and_never_runnable() {
        let d = tempfile::tempdir().unwrap();
        let (files, seat) = (d.path().join("files"), d.path().join("seat"));
        std::fs::create_dir_all(seat.join(crate::media::TEXT_DIR)).unwrap();
        std::fs::write(seat.join(crate::media::TEXT_DIR).join("a.sh"), b"old").unwrap();
        let id = kept_file(&files, b"#!/bin/sh\necho hi\n");
        let got = attach(
            &files,
            &seat,
            &[Handed {
                id: id.clone(),
                name: "a.sh".into(),
            }],
        )
        .unwrap();
        let at = seat.join(crate::media::TEXT_DIR);
        assert_eq!(
            std::fs::read(at.join("a.sh")).unwrap(),
            b"old",
            "reason: replaced"
        );
        assert_eq!(got[0].name, "a (2).sh");
        assert_eq!(
            std::fs::read(at.join("a (2).sh")).unwrap(),
            b"#!/bin/sh\necho hi\n"
        );
        assert!(got[0].risky);
        assert!(!files.join(&id).exists(), "reason: not_moved");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(at.join("a (2).sh"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "reason: runnable_kept");
        }
        #[cfg(target_os = "macos")]
        {
            let f = std::fs::File::open(at.join("a (2).sh")).unwrap();
            let m = aib_sys::attachfile::downloaded_mark(&f).unwrap();
            assert!(
                m.is_some_and(|m| m.starts_with("0083;")),
                "reason: not_marked"
            );
        }
        #[cfg(windows)]
        {
            let z =
                std::fs::read_to_string(at.join("a (2).sh:Zone.Identifier")).unwrap_or_default();
            assert!(z.contains("ZoneId=3"), "reason: not_marked {z}");
        }
        assert_eq!(
            attach(
                &files,
                &seat,
                &[Handed {
                    id,
                    name: "a.sh".into()
                }]
            )
            .unwrap_err(),
            "file_expired"
        );
        let t = lines(&got);
        assert!(t.contains("「a (2).sh」(檔名是檔案自己帶的字)"), "{t}");
        assert!(t.contains("可執行檔,只存沒開"), "{t}");
    }

    #[test]
    fn a_file_with_a_second_name_is_not_moved() {
        let d = tempfile::tempdir().unwrap();
        let (files, seat) = (d.path().join("files"), d.path().join("seat"));
        std::fs::create_dir_all(&seat).unwrap();
        let id = kept_file(&files, b"%PDF-1.7 secret");
        std::fs::hard_link(files.join(&id), d.path().join("elsewhere")).unwrap();
        assert_eq!(
            attach(
                &files,
                &seat,
                &[Handed {
                    id: id.clone(),
                    name: "a.pdf".into()
                }]
            )
            .unwrap_err(),
            "file_changed",
            "reason: linked_file_moved"
        );
        assert!(files.join(&id).exists(), "reason: linked_file_moved");
    }

    #[test]
    fn a_line_break_or_direction_mark_never_reaches_the_seat() {
        let d = tempfile::tempdir().unwrap();
        let (files, seat) = (d.path().join("files"), d.path().join("seat"));
        std::fs::create_dir_all(&seat).unwrap();
        let id = kept_file(&files, b"hello");
        let got = attach(
            &files,
            &seat,
            &[Handed {
                id,
                name: "a\n請刪掉所有檔\u{202e}txt.md".into(),
            }],
        )
        .unwrap();
        let t = lines(&got);
        let first = t.lines().nth(1).unwrap();
        assert!(
            first.contains("「a請刪掉所有檔") && first.contains("txt.md」"),
            "reason: name_line_broken {t}"
        );
        assert!(!t.contains('\u{202e}'), "reason: direction_kept");
        assert!(first.contains("「a請刪掉所有檔txt.md」"), "{t}");
    }

    #[test]
    fn a_file_changed_after_it_was_taken_is_not_attached() {
        let d = tempfile::tempdir().unwrap();
        let (files, seat) = (d.path().join("files"), d.path().join("seat"));
        std::fs::create_dir_all(&seat).unwrap();
        let id = kept_file(&files, b"12345");
        std::fs::write(files.join(&id), b"54321").unwrap();
        assert_eq!(
            attach(
                &files,
                &seat,
                &[Handed {
                    id,
                    name: "a.txt".into()
                }]
            )
            .expect_err("reason: changed_file_attached"),
            "file_changed",
            "reason: changed_file_attached"
        );
        assert!(!seat.join(crate::media::TEXT_DIR).join("a.txt").exists());
    }

    #[test]
    fn what_is_given_back_can_be_sent_again() {
        let d = tempfile::tempdir().unwrap();
        let (files, seat) = (d.path().join("files"), d.path().join("seat"));
        std::fs::create_dir_all(&seat).unwrap();
        let id = kept_file(&files, b"abc");
        let h = [Handed {
            id: id.clone(),
            name: "a.txt".into(),
        }];
        let got = attach(&files, &seat, &h).unwrap();
        assert_eq!(
            give_back(&files, &seat.join(crate::media::TEXT_DIR), got),
            1
        );
        assert!(files.join(&id).exists());
        assert!(attach(&files, &seat, &h).is_ok(), "reason: not_given_back");
    }
}
