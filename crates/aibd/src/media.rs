//! Pictures the person hands to a seat (5b560 12-08, Andy 「截圖還是無法貼到對話框中」;
//! aeb5c RECEIPT-paste-image-repro-aeb5c-1208: the page half is on main, this is aibd's half,
//! redone on main after a9136's 11-21 BUNDLE-web-capture, whose store tables, screen capture
//! and WebP are not taken).
//!
//! - `media_put {png_base64}` or `{data_base64, mime?}`: the built-in page in this pairing keeps
//!   one picture (PNG, JPEG, WebP or GIF, told by its first bytes; a `mime` that says another
//!   kind is refused), at most [`PUT_MAX`] bytes, under a name aibd makes (`md_<16 hex>.<ext>`)
//!   in aibd's own `media` folder (`media.noindex` on a new macOS install). 201
//!   `{media_id, mime, bytes}`. What says where or by what it was taken is taken out first
//!   ([`without_meta`]); a picture whose header says more than [`SIDE_MAX`] a side or
//!   [`PIXELS_MAX`] in all is refused (`too_many_pixels`). Past [`KEEP_COUNT`] files or
//!   [`KEEP_BYTES`] the oldest go, but never one on a post nor one kept in the last
//!   [`YOUNG_SECS`] ([`prune`]; 9ad07 12-16 condition E: a picture on a post goes only once its
//!   thread is gone).
//! - `GET /api/v1/media/{id}` ([`read`]; afb95 TABLE-chat-access-afb95-1216 §5): a picture on a
//!   post, to the built-in page and a carried pairing's page only (they read every post's
//!   words); a user folder page, a preview and any token but a page's: 403. Its kind by its
//!   bytes, `nosniff`, `default-src 'none'`, `private, no-store`.
//! - `seat_input {…, media: [id …]}` and `thread_send {…, media: [id …]}` (1 to the page's
//!   number, [`crate::attach_limit`]: 8 by default, never past [`ATTACH_MAX`]): each picture is
//!   copied into the called seat's own folder, under [`ATTACH_DIR`], and its path is put under
//!   the words that seat is typed ([`with_pictures`]).
//!   A picture that is not there, or a copy that fails, sends nothing (`attach_failed`).
//! - `text_put {text}` (B42, the B42 design r0; afb95 on the B42 design):
//!   the built-in page in this pairing keeps one long text the person pasted (1 byte to
//!   [`TEXT_MAX`] of UTF-8, no NUL: refused, never cut or changed) as `md_<16 hex>.txt` in the same
//!   folder, under the same limits. 201 `{media_id, kind, bytes, chars, lines, sha256}`.
//!   `seat_input {…, media}` takes its id too: the text is copied into the seat's own
//!   [`TEXT_DIR`] and the seat is typed one line for it (its length, the first 16 hex of its
//!   SHA-256 and its path; never a word of it, [`with_attachments`]). A thread post takes
//!   pictures only (a long text goes to one seat; the B42 design r0 Q2).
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
/// Files kept at most, besides those on a post; the oldest go first.
pub const KEEP_COUNT: usize = 200;
/// Bytes kept at most, besides those on a post; the oldest go first.
pub const KEEP_BYTES: u64 = 512 * 1024 * 1024;
/// A file kept this recently is never pruned: it may be on its way into a post (copied to the
/// called seats, the post not yet written).
pub const YOUNG_SECS: u64 = 3600;
/// One side of a picture at most, in pixels, when its header says.
pub const SIDE_MAX: u32 = 32_768;
/// A picture's pixels at most (width × height), when its header says.
pub const PIXELS_MAX: u64 = 100_000_000;
/// The read route's answer: nothing in it runs, nothing guesses its kind, nothing keeps it.
pub const READ_CSP: &str = "default-src 'none'";
/// The read route's cache rule.
pub const READ_CACHE: &str = "private, no-store";
/// Attachments one text carries at most whatever the page sets: the ceiling of
/// [`crate::attach_limit`]'s number (8 by default), which aibd holds a text to before this.
pub const ATTACH_MAX: usize = 12;
/// The folder in a seat's own folder the pictures handed to it go to.
pub const ATTACH_DIR: &str = "附圖";
/// What [`ATTACH_DIR`]'s `.gitignore` says: nothing in it is a repository's.
pub const IGNORE_ALL: &str = "*\n";
/// The act that keeps a long text the person pasted (B42).
pub const TEXT_PUT: &str = "text_put";
/// One long text at most: 2 MiB of UTF-8 (the B42 design r0 2.1). The act route's
/// [`ACT_BODY_MAX`] holds it even with every byte escaped six-fold in JSON (afb95 L1).
pub const TEXT_MAX: usize = 2 * 1024 * 1024;
/// A kept long text's extension in aibd's media folder.
pub const TEXT_EXT: &str = "txt";
/// The folder in a seat's own folder the long texts handed to it go to.
pub const TEXT_DIR: &str = "附件";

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

/// The width and height `b`'s header says (a PNG's IHDR, a GIF's screen, a JPEG's frame, a
/// WebP's first chunk); `None` when it does not read.
pub fn size_of(b: &[u8]) -> Option<(u32, u32)> {
    match sniff(b)? {
        "image/png" => {
            if b.get(12..16)? != b"IHDR" {
                return None;
            }
            Some((be32(b.get(16..20)?)?, be32(b.get(20..24)?)?))
        }
        "image/gif" => {
            let w = u16::from_le_bytes([*b.get(6)?, *b.get(7)?]);
            let h = u16::from_le_bytes([*b.get(8)?, *b.get(9)?]);
            Some((u32::from(w), u32::from(h)))
        }
        "image/jpeg" => {
            let (parts, _) = jpeg_parts(b)?;
            let &(_, at, end) = parts
                .iter()
                .find(|(m, _, _)| (0xc0..=0xcf).contains(m) && ![0xc4, 0xc8, 0xcc].contains(m))?;
            if end < at + 9 {
                return None;
            }
            let h = u16::from_be_bytes([*b.get(at + 5)?, *b.get(at + 6)?]);
            let w = u16::from_be_bytes([*b.get(at + 7)?, *b.get(at + 8)?]);
            Some((u32::from(w), u32::from(h)))
        }
        "image/webp" => {
            let chunks = webp_chunks(b)?;
            let &(cc, at, end) = chunks.first()?;
            let d = b.get(at + 8..end)?;
            let le24 = |x: &[u8]| u32::from_le_bytes([x[0], x[1], x[2], 0]);
            match &cc {
                b"VP8X" if d.len() >= 10 => Some((1 + le24(&d[4..7]), 1 + le24(&d[7..10]))),
                b"VP8 " if d.len() >= 10 && d[3..6] == [0x9d, 0x01, 0x2a] => Some((
                    u32::from(u16::from_le_bytes([d[6], d[7]]) & 0x3fff),
                    u32::from(u16::from_le_bytes([d[8], d[9]]) & 0x3fff),
                )),
                b"VP8L" if d.len() >= 5 && d[0] == 0x2f => {
                    let v = u32::from_le_bytes([d[1], d[2], d[3], d[4]]);
                    Some(((v & 0x3fff) + 1, ((v >> 14) & 0x3fff) + 1))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn be32(x: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(x.try_into().ok()?))
}

/// Whether `b`'s header says more than [`SIDE_MAX`] a side or [`PIXELS_MAX`] in all (one whose
/// header does not read is not refused for it: its first bytes already say its kind).
pub fn too_big(b: &[u8]) -> bool {
    size_of(b).is_some_and(|(w, h)| {
        w > SIDE_MAX || h > SIDE_MAX || u64::from(w) * u64::from(h) > PIXELS_MAX
    })
}

/// A JPEG's marker segments: (marker, first byte, end) each.
type JpegSegments = Vec<(u8, usize, usize)>;

/// A JPEG's marker segments before its scan, each (marker, first byte, end), and where its scan
/// (or its end) starts; `None` when they do not read to there.
fn jpeg_parts(b: &[u8]) -> Option<(JpegSegments, usize)> {
    if !b.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let (mut i, mut out) = (2usize, Vec::new());
    loop {
        if *b.get(i)? != 0xff {
            return None;
        }
        let m = *b.get(i + 1)?;
        if m == 0xff {
            i += 1; // a fill byte
            continue;
        }
        if m == 0xda || m == 0xd9 {
            return Some((out, i));
        }
        if m == 0x01 || (0xd0..=0xd7).contains(&m) {
            out.push((m, i, i + 2));
            i += 2;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]));
        let end = i.checked_add(2 + len)?;
        if len < 2 || end > b.len() {
            return None;
        }
        out.push((m, i, end));
        i = end;
    }
}

/// A JPEG's segments that may say where or by what it was taken: APP1 (EXIF, XMP), APP13
/// (Photoshop / IPTC).
const JPEG_META: [u8; 2] = [0xe1, 0xed];
/// A PNG's chunks that may: eXIf and the three text chunks (XMP rides in iTXt).
const PNG_META: [&[u8]; 4] = [b"eXIf", b"tEXt", b"zTXt", b"iTXt"];
/// A WebP's chunks that may.
const WEBP_META: [&[u8; 4]; 2] = [b"EXIF", b"XMP "];

/// Each `*_strip`: `None` when its parts do not read, `Some(None)` when it has nothing to take,
/// else the bytes without it (afb95 REVIEW-rv1216 N1d: the page is told which were not read).
type Stripped = Option<Option<Vec<u8>>>;

fn jpeg_strip(b: &[u8]) -> Stripped {
    let (parts, scan) = jpeg_parts(b)?;
    if !parts.iter().any(|(m, _, _)| JPEG_META.contains(m)) {
        return Some(None);
    }
    let mut out = b.get(..2)?.to_vec();
    for &(m, at, end) in &parts {
        if !JPEG_META.contains(&m) {
            out.extend_from_slice(b.get(at..end)?);
        }
    }
    out.extend_from_slice(b.get(scan..)?);
    Some(Some(out))
}

fn png_strip(b: &[u8]) -> Stripped {
    let (mut i, mut keep, mut dropped) = (8usize, Vec::new(), false);
    loop {
        let len = usize::try_from(be32(b.get(i..i + 4)?)?).ok()?;
        let end = i.checked_add(12)?.checked_add(len)?;
        if end > b.len() {
            return None;
        }
        let kind = b.get(i + 4..i + 8)?;
        if PNG_META.contains(&kind) {
            dropped = true;
        } else {
            keep.push((i, end));
        }
        i = end;
        if kind == b"IEND" {
            break;
        }
    }
    // what follows IEND is no part of the picture (it may be anything): not carried
    if !dropped && b.len() == i {
        return Some(None);
    }
    let mut out = b.get(..8)?.to_vec();
    for (at, end) in keep {
        out.extend_from_slice(b.get(at..end)?);
    }
    Some(Some(out))
}

/// A WebP's chunks after `RIFF <size> WEBP`, each (fourcc, first byte, end with its pad byte);
/// `None` when they do not read to the end (the last may lack its pad byte).
fn webp_chunks(b: &[u8]) -> Option<Vec<([u8; 4], usize, usize)>> {
    let (mut i, mut out) = (12usize, Vec::new());
    while i < b.len() {
        let cc: [u8; 4] = b.get(i..i + 4)?.try_into().ok()?;
        let n: [u8; 4] = b.get(i + 4..i + 8)?.try_into().ok()?;
        let size = usize::try_from(u32::from_le_bytes(n)).ok()?;
        let body_end = i.checked_add(8)?.checked_add(size)?;
        let end = body_end.checked_add(size % 2)?;
        if end > b.len() {
            if body_end == b.len() {
                out.push((cc, i, body_end));
                break;
            }
            return None;
        }
        out.push((cc, i, end));
        i = end;
    }
    Some(out)
}

fn webp_strip(b: &[u8]) -> Stripped {
    let chunks = webp_chunks(b)?;
    if !chunks.iter().any(|(cc, _, _)| WEBP_META.contains(&cc)) {
        return Some(None);
    }
    let mut out = b.get(..12)?.to_vec();
    for (cc, at, end) in chunks {
        if WEBP_META.contains(&&cc) {
            continue;
        }
        let from = out.len();
        out.extend_from_slice(b.get(at..end)?);
        if &cc == b"VP8X" {
            // the flags no longer say EXIF (0x08) or XMP (0x04) is there
            if let Some(f) = out.get_mut(from + 8) {
                *f &= !0x0c;
            }
        }
    }
    let size = u32::try_from(out.len() - 8).ok()?;
    out.get_mut(4..8)?.copy_from_slice(&size.to_le_bytes());
    Some(Some(out))
}

/// The one GIF application extension kept: the loop count of an animation.
const GIF_LOOP: &[u8; 11] = b"NETSCAPE2.0";

/// Where a GIF's data sub-blocks starting at `i` end (after their 0 terminator).
fn gif_blocks_end(b: &[u8], mut i: usize) -> Option<usize> {
    loop {
        let n = usize::from(*b.get(i)?);
        i = i.checked_add(1)?;
        if n == 0 {
            return Some(i);
        }
        i = i.checked_add(n)?;
    }
}

/// A GIF without its application extensions (XMP rides in one, `XMP DataXMP`; the loop count's
/// `NETSCAPE2.0` kept only as exactly its one sub-block `3, 1, lo, hi`), its comments and its
/// plain text extensions, and without what follows its trailer (afb95 REVIEW-batch-1216 N1,
/// REVIEW-rv1216 N1a–N1c).
fn gif_strip(b: &[u8]) -> Stripped {
    let table = |packed: u8| {
        if packed & 0x80 == 0 {
            0
        } else {
            3usize << ((packed & 7) + 1)
        }
    };
    let mut i = 13usize.checked_add(table(*b.get(10)?))?;
    let (head, mut keep, mut dropped) = (i, Vec::new(), false);
    loop {
        match *b.get(i)? {
            0x3b => break,
            0x21 => {
                let label = *b.get(i + 1)?;
                let end = gif_blocks_end(b, i + 2)?;
                let app = label == 0xff;
                let looped = app
                    && b.get(i + 2) == Some(&11)
                    && b.get(i + 3..i + 14) == Some(&GIF_LOOP[..])
                    && b.get(i + 14..i + 16) == Some(&[3, 1][..])
                    && end == i + 19;
                if (app && !looped) || label == 0xfe || label == 0x01 {
                    dropped = true;
                } else {
                    keep.push((i, end));
                }
                i = end;
            }
            0x2c => {
                let at = i;
                i = i.checked_add(10)?.checked_add(table(*b.get(i + 9)?))?;
                // the LZW code size, then the pixels' sub-blocks
                let end = gif_blocks_end(b, i.checked_add(1)?)?;
                keep.push((at, end));
                i = end;
            }
            _ => return None,
        }
    }
    // the trailer is the last byte: what follows it is not carried
    if !dropped && b.len() == i + 1 {
        return Some(None);
    }
    let mut out = b.get(..head)?.to_vec();
    for (at, end) in keep {
        out.extend_from_slice(b.get(at..end)?);
    }
    out.push(0x3b);
    Some(Some(out))
}

/// `b` without what may say where or by what it was taken (9ad07 12-16 condition E): a JPEG's
/// APP1 / APP13, a PNG's eXIf and text chunks, a WebP's EXIF and XMP (its VP8X flags told), a
/// GIF's application extensions but its loop count, and its comments. `b` as it is when it has
/// none and when its parts do not read: never cut short.
pub fn without_meta(b: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    strip_meta(b).0
}

/// [`without_meta`], and whether `b`'s parts did not read, so what may be in it was kept
/// (afb95 REVIEW-rv1216 N1d: the upload says `meta_kept`).
pub fn strip_meta(b: &[u8]) -> (std::borrow::Cow<'_, [u8]>, bool) {
    let stripped = match sniff(b) {
        Some("image/jpeg") => jpeg_strip(b),
        Some("image/png") => png_strip(b),
        Some("image/webp") => webp_strip(b),
        Some("image/gif") => gif_strip(b),
        _ => None,
    };
    match stripped {
        Some(Some(v)) if sniff(&v) == sniff(b) => (std::borrow::Cow::Owned(v), false),
        Some(None) => (std::borrow::Cow::Borrowed(b), false),
        _ => (std::borrow::Cow::Borrowed(b), true),
    }
}

/// `md_` and 16 lowercase hex digits: the only names a picture has.
pub fn id_ok(s: &str) -> bool {
    s.strip_prefix("md_").is_some_and(|h| {
        h.len() == 16
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// Pictures kept from the built-in page itself (`media_put`, `screen_capture`) at most, newest
/// kept: what [`from_page`] remembers.
pub const PAGE_IDS_MAX: usize = 500;

fn page_ids() -> &'static std::sync::Mutex<std::collections::VecDeque<String>> {
    static P: std::sync::OnceLock<std::sync::Mutex<std::collections::VecDeque<String>>> =
        std::sync::OnceLock::new();
    P.get_or_init(Default::default)
}

/// `id` was kept from the built-in page itself (afb95 DESIGN-artifact-post r2 N1: what a seat
/// posted is kept in the same folder under the same kind of name).
pub fn mark_page(id: &str) {
    let mut g = page_ids()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    g.push_back(id.to_owned());
    while g.len() > PAGE_IDS_MAX {
        g.pop_front();
    }
}

/// Whether `id` was kept from the built-in page by this aibd since it started (after a restart
/// the page sends the picture again).
pub fn from_page(id: &str) -> bool {
    page_ids()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .any(|x| x == id)
}

/// aibd's own media folder.
pub fn media_dir(data: &Path) -> PathBuf {
    crate::folders::folder(data, "media")
}

/// Where what is handed to a seat is written: `<seat folder>/<name>` ([`ATTACH_DIR`] for
/// pictures, [`TEXT_DIR`] for long texts), held open.
///
/// On unix (afb95 REVIEW-pr965 L1) the seat's folder is opened without following a link, the
/// folder `<name>` is made and opened under that handle the same way, and every file is opened
/// under its handle (`openat`, create-new, no link followed): a folder swapped for a link after it
/// was opened is never written through.
///
/// On Windows (afb95 REVIEW-pr965-567822b5f2 L1: a junction needs no privilege there) the seat's
/// folder and `<name>` are held open, not through a reparse point, and without delete sharing
/// (neither can be renamed or removed while held); `<name>` must be the seat folder's own child by
/// the system's final path. Each file is opened by its path, not through a reparse point, and is
/// used only when its final path is the folder's plus its name: one made anywhere else is taken
/// back by its handle before a byte is written. While the folder is held no folder above it can be
/// renamed (measured on andywin 12-08), but a junction already on the way is not held and can be
/// pointed elsewhere (afb95 REVIEW-pr965-e866a3fcf4 L1): there the final-path checks are the wall.
/// The same for 附件 (long texts, 18992 REVIEW #971 M1) as for 附圖.
pub(crate) struct AttachDir {
    /// `<seat folder>/<name>`: the paths the seat is told.
    pub(crate) dir: PathBuf,
    #[cfg(unix)]
    fd: std::os::fd::OwnedFd,
    /// The seat's folder and 附圖, held; 附圖's final path.
    #[cfg(windows)]
    held: (std::fs::File, std::fs::File, Vec<u16>),
}

impl AttachDir {
    #[cfg(unix)]
    fn open(seat_dir: &Path, name: &str) -> std::io::Result<Self> {
        use nix::fcntl::{openat, OFlag};
        use nix::sys::stat::Mode;
        use std::os::unix::fs::OpenOptionsExt;
        let seat = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_DIRECTORY | nix::libc::O_NOFOLLOW)
            .open(seat_dir)?;
        match nix::sys::stat::mkdirat(&seat, name, Mode::S_IRWXU) {
            Ok(()) | Err(nix::errno::Errno::EEXIST) => {}
            Err(e) => return Err(e.into()),
        }
        let fd = openat(
            &seat,
            name,
            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
            Mode::empty(),
        )?;
        Ok(Self {
            dir: seat_dir.join(name),
            fd,
        })
    }

    #[cfg(windows)]
    fn open(seat_dir: &Path, name: &str) -> std::io::Result<Self> {
        Self::open_then(seat_dir, name, || {})
    }

    /// [`Self::open`], with `between` run once the seat's folder is held (a test swaps a junction
    /// above it there).
    #[cfg(windows)]
    fn open_then(seat_dir: &Path, name: &str, between: impl FnOnce()) -> std::io::Result<Self> {
        let seat = win::hold_dir(seat_dir)?;
        between();
        let dir = seat_dir.join(name);
        match std::fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let attach = win::hold_dir(&dir)?;
        let at = aib_sys::fileid::final_path(&attach)?;
        if at != win::child(&aib_sys::fileid::final_path(&seat)?, name) {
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

/// The identity of an open file: device and inode (Unix), volume and file id (Windows).
#[cfg(unix)]
type Ident = (u64, u64);
#[cfg(windows)]
type Ident = aib_sys::fileid::FileId;

/// A file waiting in aibd's own `files/` (any file the page sent, SPEC-paste-any-file), held open
/// and never through a link.
pub(crate) struct FileOut {
    file: std::fs::File,
    #[cfg(unix)]
    dir: std::os::fd::OwnedFd,
    #[cfg(unix)]
    name: std::ffi::CString,
    #[cfg(windows)]
    path: PathBuf,
    ident: Ident,
}

impl FileOut {
    /// `<files>/<id>`, opened without following a link.
    pub(crate) fn open(files: &Path, id: &str) -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            use nix::fcntl::{openat, OFlag};
            use nix::sys::stat::Mode;
            use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
            let dir: std::os::fd::OwnedFd = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_DIRECTORY)
                .open(files)?
                .into();
            let fd = openat(
                &dir,
                id,
                OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
                Mode::empty(),
            )?;
            let file = std::fs::File::from(fd);
            let m = file.metadata()?;
            Ok(Self {
                ident: (m.dev(), m.ino()),
                file,
                dir,
                name: std::ffi::CString::new(id).map_err(std::io::Error::other)?,
            })
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let path = files.join(id);
            let file = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(win::OPEN_REPARSE_POINT)
                .open(&path)?;
            if file.metadata()?.file_type().is_symlink() {
                return Err(std::io::Error::other("a link"));
            }
            let ident = aib_sys::fileid::of(&path, false)?;
            Ok(Self { file, path, ident })
        }
    }

    /// A plain file of `bytes` bytes with this one name (afb95 L1: one linked from elsewhere
    /// beforehand would change with it).
    pub(crate) fn one_plain_file_of(&self, bytes: u64) -> bool {
        let Ok(m) = self.file.metadata() else {
            return false;
        };
        #[cfg(unix)]
        let one = {
            use std::os::unix::fs::MetadataExt;
            m.nlink() == 1
        };
        #[cfg(windows)]
        let one = aib_sys::attachfile::links(&self.file).is_ok_and(|n| n == 1);
        m.is_file() && !m.file_type().is_symlink() && m.len() == bytes && one
    }
}

/// Move `from_dir/from` to `to_dir/to`, never over a file there (a file given back to aibd).
pub(crate) fn move_file_no_replace(
    from_dir: &Path,
    from: &str,
    to_dir: &Path,
    to: &str,
) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::fd::AsFd;
        use std::os::unix::fs::OpenOptionsExt;
        let open = |d: &Path| {
            std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_DIRECTORY)
                .open(d)
        };
        let (a, b) = (open(from_dir)?, open(to_dir)?);
        let (f, t) = (
            std::ffi::CString::new(from).map_err(std::io::Error::other)?,
            std::ffi::CString::new(to).map_err(std::io::Error::other)?,
        );
        aib_sys::attachfile::move_no_replace(a.as_fd(), &f, b.as_fd(), &t)
    }
    #[cfg(windows)]
    {
        aib_sys::attachfile::move_no_replace(&from_dir.join(from), &to_dir.join(to))
    }
}

impl AttachDir {
    /// The seat's `附件/` for files, its `.gitignore` made when it is not there (left as it is
    /// when it is; afb95 N1).
    pub(crate) fn open_for_files(seat_dir: &Path) -> std::io::Result<Self> {
        let d = Self::open(seat_dir, TEXT_DIR)?;
        match d.write_new(".gitignore", IGNORE_ALL.as_bytes()) {
            Ok(()) => Ok(d),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(d),
            Err(e) => Err(e),
        }
    }

    /// Move `src` in as `name`, never over a file there (`AlreadyExists`); to another disk it is
    /// copied into a new file and the kept one taken away. `true`: copied.
    pub(crate) fn move_in(&self, src: &FileOut, name: &str) -> std::io::Result<bool> {
        #[cfg(unix)]
        {
            use std::os::fd::AsFd;
            let to = std::ffi::CString::new(name).map_err(std::io::Error::other)?;
            match aib_sys::attachfile::move_no_replace(
                src.dir.as_fd(),
                &src.name,
                self.fd.as_fd(),
                &to,
            ) {
                Ok(()) => Ok(false),
                Err(e) if e.raw_os_error() == Some(nix::libc::EXDEV) => {
                    use nix::fcntl::OFlag;
                    use nix::sys::stat::Mode;
                    let create = OFlag::O_EXCL
                        | OFlag::O_CREAT
                        | OFlag::O_WRONLY
                        | OFlag::O_NOFOLLOW
                        | OFlag::O_CLOEXEC;
                    let fd =
                        nix::fcntl::openat(&self.fd, name, create, Mode::S_IRUSR | Mode::S_IWUSR)?;
                    let mut out = std::fs::File::from(fd);
                    std::io::copy(&mut &src.file, &mut out)?;
                    out.sync_all()?;
                    nix::unistd::unlinkat(
                        &src.dir,
                        src.name.as_c_str(),
                        nix::unistd::UnlinkatFlags::NoRemoveDir,
                    )?;
                    Ok(true)
                }
                Err(e) => Err(e),
            }
        }
        #[cfg(windows)]
        {
            match aib_sys::attachfile::move_no_replace(&src.path, &self.dir.join(name)) {
                Ok(()) => Ok(false),
                Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
                    use std::os::windows::fs::OpenOptionsExt;
                    let mut out = std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .access_mode(win::GENERIC_WRITE | win::DELETE)
                        .custom_flags(win::OPEN_REPARSE_POINT)
                        .open(self.dir.join(name))?;
                    if !self.is_mine(&out, name) {
                        let _ = aib_sys::fileid::remove_open(&out);
                        return Err(std::io::Error::other("not under 附件"));
                    }
                    std::io::copy(&mut &src.file, &mut out)?;
                    out.sync_all()?;
                    std::fs::remove_file(&src.path)?;
                    Ok(true)
                }
                Err(e) => Err(e),
            }
        }
    }

    /// `name`, just moved in from `src`: a plain file with one name, the same file when it was
    /// moved (not copied), made 0600. Opened for reading, never through a link.
    pub(crate) fn open_moved(
        &self,
        name: &str,
        src: &FileOut,
        copied: bool,
    ) -> std::io::Result<std::fs::File> {
        #[cfg(unix)]
        {
            use nix::fcntl::{openat, OFlag};
            use nix::sys::stat::Mode;
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let fd = openat(
                &self.fd,
                name,
                OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
                Mode::empty(),
            )?;
            let f = std::fs::File::from(fd);
            let m = f.metadata()?;
            if !m.is_file() || m.nlink() != 1 || (!copied && (m.dev(), m.ino()) != src.ident) {
                return Err(std::io::Error::other("not the file taken"));
            }
            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            Ok(f)
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let p = self.dir.join(name);
            let f = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(win::OPEN_REPARSE_POINT)
                .open(&p)?;
            let m = f.metadata()?;
            let same = copied || aib_sys::fileid::of(&p, false).is_ok_and(|i| i == src.ident);
            if !m.is_file()
                || m.file_type().is_symlink()
                || !self.is_mine(&f, name)
                || !aib_sys::attachfile::links(&f).is_ok_and(|n| n == 1)
                || !same
            {
                return Err(std::io::Error::other("not the file taken"));
            }
            Ok(f)
        }
    }

    /// Mark `name` (open as `f`) as downloaded: the system asks before it is opened (a hint).
    pub(crate) fn mark(&self, f: &std::fs::File, name: &str, now_secs: u64) {
        #[cfg(target_os = "macos")]
        {
            let _ = name;
            let _ = aib_sys::attachfile::mark_downloaded(f, now_secs);
        }
        #[cfg(windows)]
        {
            let _ = (f, now_secs);
            let _ = std::fs::write(
                self.dir.join(format!("{name}:Zone.Identifier")),
                "[ZoneTransfer]\r\nZoneId=3\r\n",
            );
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            let _ = (f, name, now_secs);
        }
    }

    /// Take `name` away again (it is not the file aibd took).
    pub(crate) fn take_away(&self, name: &str) {
        #[cfg(unix)]
        {
            let _ = nix::unistd::unlinkat(&self.fd, name, nix::unistd::UnlinkatFlags::NoRemoveDir);
        }
        #[cfg(windows)]
        {
            let _ = std::fs::remove_file(self.dir.join(name));
        }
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
    if too_big(bytes) {
        return Err("too_many_pixels");
    }
    let ext = ext_of(kind).ok_or("not_a_picture")?;
    crate::folders::ensure(dir).map_err(|_| "internal")?;
    let id = crate::sessions::new_id("md_").map_err(|_| "internal")?;
    let file = format!("{id}.{ext}");
    write_new(dir, &file, &without_meta(bytes)).map_err(|_| "internal")?;
    Ok((id, kind))
}

/// Past `count` files or `bytes`, the oldest go; never `keep` (the one just kept), one whose id
/// is in `held` (on a post: neither counted nor taken), nor one kept less than [`YOUNG_SECS`]
/// before `now`.
pub fn prune(
    dir: &Path,
    keep: &str,
    held: &std::collections::HashSet<String>,
    now: std::time::SystemTime,
    count: usize,
    bytes: u64,
) {
    let young = now
        .checked_sub(std::time::Duration::from_secs(YOUNG_SECS))
        .unwrap_or(std::time::UNIX_EPOCH);
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut all: Vec<(std::time::SystemTime, String, u64)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let (id, ext) = name.split_once('.')?;
            if !id_ok(id) || (ext_of_ext(ext).is_none() && ext != TEXT_EXT) || held.contains(id) {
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
    for (when, name, len) in all {
        if name == keep {
            continue;
        }
        if n < count && total + len <= bytes {
            n += 1;
            total += len;
        } else if when > young {
            // kept within the hour: may be on its way into a post; it stays, uncounted
        } else {
            let _ = std::fs::remove_file(dir.join(&name));
        }
    }
}

fn ext_of_ext(ext: &str) -> Option<&'static str> {
    KINDS.iter().find(|(_, e)| *e == ext).map(|(m, _)| *m)
}

/// `media` of a body: `None` when absent, the ids when 1..=[`ATTACH_MAX`] of aibd's (the page's
/// number is held before: [`crate::attach_limit::check`]).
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
    let into = AttachDir::open(seat_dir, ATTACH_DIR).map_err(|_| "seat_folder")?;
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

/// Why `t` is not a long text aibd keeps (`empty`, `text_too_long`, `text_has_nul`), or `None`.
/// A NUL is refused, never taken out: the page takes it out, so the SHA-256 the page shows is
/// the one the seat's copy has (the B42 design r0 2.1).
pub fn text_refused(t: &str) -> Option<&'static str> {
    if t.is_empty() {
        Some("empty")
    } else if t.len() > TEXT_MAX {
        Some("text_too_long")
    } else if t.contains('\0') {
        Some("text_has_nul")
    } else {
        None
    }
}

/// The SHA-256 of `b` in lowercase hex.
pub fn sha_hex(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// Keep the long text `text` in `dir` as `<id>.txt` (aibd's name, never a word of the text);
/// the new id, or why not.
pub fn put_text(dir: &Path, text: &str) -> Result<String, &'static str> {
    if let Some(why) = text_refused(text) {
        return Err(why);
    }
    crate::folders::ensure(dir).map_err(|_| "internal")?;
    let id = crate::sessions::new_id("md_").map_err(|_| "internal")?;
    let file = format!("{id}.{TEXT_EXT}");
    write_new(dir, &file, text.as_bytes()).map_err(|_| "internal")?;
    Ok(id)
}

/// The kept long text `id` in `dir`: its file name and words, only when it is still one aibd
/// keeps (UTF-8, no NUL, at most [`TEXT_MAX`]).
pub fn find_text(dir: &Path, id: &str) -> Option<(String, String)> {
    if !id_ok(id) {
        return None;
    }
    let file = format!("{id}.{TEXT_EXT}");
    let words = String::from_utf8(read_plain(&dir.join(&file)).ok()?).ok()?;
    text_refused(&words).is_none().then_some((file, words))
}

/// A long text put into a seat's [`TEXT_DIR`]: what the seat is told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextCopy {
    /// Its path in the seat's folder.
    pub path: PathBuf,
    /// Its length in characters (what the page shows as N 字).
    pub chars: usize,
    /// The first 16 hex of its SHA-256.
    pub sha16: String,
}

/// What [`attach_all`] put into a seat's folder, in the order asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attached {
    /// Long texts, in [`TEXT_DIR`].
    pub texts: Vec<TextCopy>,
    /// Pictures, in [`ATTACH_DIR`].
    pub pictures: Vec<PathBuf>,
}

/// Copy the kept long texts and pictures `ids` into the seat's folder: a long text into
/// `<seat_dir>/附件/` (a new file, never through a link; the same text again is the file already
/// there), the rest through [`attach`] into `附圖/`. Every long text is read before anything is
/// written; an id that is neither is `not_found`.
pub fn attach_all(media: &Path, seat_dir: &Path, ids: &[String]) -> Result<Attached, &'static str> {
    let (mut texts, mut pictures) = (Vec::new(), Vec::new());
    for id in ids {
        match find_text(media, id) {
            Some(t) => texts.push(t),
            None => pictures.push(id.clone()),
        }
    }
    let pictures = if pictures.is_empty() {
        Vec::new()
    } else {
        attach(media, seat_dir, &pictures)?
    };
    let mut out = Attached {
        texts: Vec::new(),
        pictures,
    };
    if texts.is_empty() {
        return Ok(out);
    }
    let into = AttachDir::open(seat_dir, TEXT_DIR).map_err(|_| "seat_folder")?;
    if let Err(e) = into.write_new(".gitignore", IGNORE_ALL.as_bytes()) {
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            return Err("seat_folder");
        }
    }
    for (file, words) in texts {
        let b = words.as_bytes();
        if let Err(e) = into.write_new(&file, b) {
            let same = e.kind() == std::io::ErrorKind::AlreadyExists
                && into.read(&file).ok().as_deref() == Some(b);
            if !same {
                return Err("seat_folder");
            }
        }
        out.texts.push(TextCopy {
            path: into.dir.join(&file),
            chars: words.chars().count(),
            sha16: sha_hex(b)[..16].to_owned(),
        });
    }
    Ok(out)
}

/// The text typed to a seat with what was handed to it: under the person's words, one
/// `[附件]` line a long text (its length, SHA-256's first 16 hex, its path; never a word of
/// it), then the pictures as [`with_pictures`] writes them.
pub fn with_attachments(text: &str, a: &Attached) -> String {
    if a.texts.is_empty() {
        return with_pictures(text, &a.pictures);
    }
    let mut t = text.to_owned();
    let mut gap = "\n\n";
    for x in &a.texts {
        t.push_str(gap);
        t.push_str(&format!(
            "[附件] 長文 {} 字 · sha {}\n{}",
            x.chars,
            x.sha16,
            x.path.display()
        ));
        gap = "\n";
    }
    if !a.pictures.is_empty() {
        t.push_str("\n[附圖]");
        for p in &a.pictures {
            t.push('\n');
            t.push_str(&p.display().to_string());
        }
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
    // §6.14 a bot seat's pictures and files go to the synced attachments folder
    if crate::duet_mailbox::is_bot(&meta.provider) {
        return crate::duet_attach::seat_folder(&meta.seat_id);
    }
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

/// What the page needs to lay out each picture before it is read (b58db 12-16): its id, kind,
/// length and, when its header says, width and height. A picture not there is its id alone.
pub fn meta_of(dir: &Path, ids: &[String]) -> Vec<Value> {
    ids.iter()
        .map(|id| match read_bytes(dir, id) {
            Some((kind, b)) => {
                let (w, h) = size_of(&b).unzip();
                json!({"id": id, "mime": kind, "bytes": b.len(), "w": w, "h": h})
            }
            None => json!({ "id": id }),
        })
        .collect()
}

/// [`meta_of`] off the async threads; nothing when it did not run.
pub async fn meta_for(st: &AppState, ids: &[String]) -> Vec<Value> {
    let (dir, ids) = (media_dir(&crate::registry::data_of(st)), ids.to_vec());
    tokio::task::spawn_blocking(move || meta_of(&dir, &ids))
        .await
        .unwrap_or_default()
}

/// Copy `ids` (long texts and pictures) into the seat's folder off the async threads.
pub async fn attach_all_to(
    st: &AppState,
    seat_id: &str,
    ids: &[String],
) -> Result<Attached, &'static str> {
    let Some(into) = seat_dir(st, seat_id).await else {
        return Err("seat_folder");
    };
    let media = media_dir(&crate::registry::data_of(st));
    let ids = ids.to_vec();
    tokio::task::spawn_blocking(move || attach_all(&media, &into, &ids))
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

/// [`prune`] `dir` after `file` was kept, leaving every picture on a post (9ad07 12-16
/// condition E); when the posts are not read, nothing goes.
async fn prune_after(st: &AppState, dir: PathBuf, file: String) {
    let db = st.messages.clone();
    let Ok(Ok(on_posts)) = tokio::task::spawn_blocking(move || db.media_on_posts()).await else {
        return;
    };
    let held: std::collections::HashSet<String> = on_posts.into_iter().collect();
    let now = std::time::SystemTime::now();
    let _ = tokio::task::spawn_blocking(move || {
        prune(&dir, &file, &held, now, KEEP_COUNT, KEEP_BYTES);
    })
    .await;
}

/// `GET /api/v1/media/{id}` (afb95 TABLE-chat-access-afb95-1216 §5): the picture `id` when a
/// post carries it and the caller reads that post's words: the built-in page, or a carried
/// pairing's page (both read every post). A user folder page (it reads a post's length and
/// SHA-256 only), a preview, a seat's token or the start-up token: 403 (a seat is handed its
/// pictures into its own folder). An id no post carries, or a file not there: 404, the same.
/// The log has its id, length and SHA-256, never a byte of it.
pub async fn read(
    axum::extract::State(st): axum::extract::State<AppState>,
    axum::Extension(c): axum::Extension<crate::guard::Caller>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    let page_only = || {
        refuse(
            StatusCode::FORBIDDEN,
            "media_page_only",
            "a picture is read by the built-in page",
        )
    };
    let crate::guard::Caller::Page(page) = c else {
        return page_only();
    };
    if page.preview || crate::seat_input::held_as_user_page(&page).await {
        return page_only();
    }
    let gone = || refuse(StatusCode::NOT_FOUND, "media_not_found", "no such picture");
    if !id_ok(&id) {
        return gone();
    }
    let (db, i2) = (st.messages.clone(), id.clone());
    let on_post = match tokio::task::spawn_blocking(move || db.post_with_media(&i2)).await {
        Ok(Ok(p)) => p,
        _ => {
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "the posts were not read",
            )
        }
    };
    if on_post.is_none() {
        return gone();
    }
    let (dir, i2) = (media_dir(&crate::registry::data_of(&st)), id.clone());
    let got = tokio::task::spawn_blocking(move || read_bytes(&dir, &i2))
        .await
        .ok()
        .flatten();
    let Some((kind, b)) = got else {
        return gone();
    };
    tracing::info!(media_id = %id, bytes = b.len(), sha256 = %sha_hex(&b), "media read");
    read_answer(kind, b)
}

/// The kept picture `id` in `dir` as the read route gives it: its kind by its bytes, and its
/// bytes without its place and camera (one kept before they were taken out at the door, too).
pub fn read_bytes(dir: &Path, id: &str) -> Option<(&'static str, Vec<u8>)> {
    let (_, b) = find(dir, id)?;
    let kind = sniff(&b)?;
    Some((kind, without_meta(&b).into_owned()))
}

/// The read route's answer for a picture of `kind`: its bytes and the headers that keep a
/// browser from guessing, running or keeping it.
pub fn read_answer(kind: &'static str, b: Vec<u8>) -> Response {
    use axum::http::header;
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, kind),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CONTENT_SECURITY_POLICY, READ_CSP),
            (header::CACHE_CONTROL, READ_CACHE),
        ],
        b,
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
    let d2 = dir.clone();
    let got = tokio::task::spawn_blocking(move || {
        // what is kept, and so its length, is the picture without its place and camera
        let (kept, meta_kept) = strip_meta(&bytes);
        let len = kept.len();
        let r = put(&d2, &bytes, mime.as_deref());
        r.map(|(id, kind)| (id, kind, len, meta_kept))
    })
    .await
    .unwrap_or(Err("internal"));
    match got {
        Ok((id, kind, len, meta_kept)) => {
            mark_page(&id);
            let file = format!("{id}.{}", ext_of(kind).unwrap_or_default());
            prune_after(&st, dir, file).await;
            (
                StatusCode::CREATED,
                Json(json!({"media_id": id, "mime": kind, "bytes": len, "meta_kept": meta_kept})),
            )
                .into_response()
        }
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
        Err("too_many_pixels") => refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_many_pixels",
            "a picture is at most 32768 pixels a side and 100 million in all",
        ),
        Err(_) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the picture was not kept",
        ),
    }
}

/// `text_put` (the caller has checked it is the built-in page in this pairing). No answer, no
/// log line and no event carries a word of the text (afb95 on the B42 design, L3).
pub async fn text_put_act(st: AppState, body: Value) -> Response {
    let fields_ok = body
        .as_object()
        .is_some_and(|o| o.keys().all(|k| matches!(k.as_str(), "type" | "text")));
    let Some(text) = body
        .get("text")
        .and_then(Value::as_str)
        .filter(|_| fields_ok)
    else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "body must be {type, text}",
        );
    };
    match text_refused(text) {
        None => {}
        Some("text_too_long") => {
            return refuse(
                StatusCode::PAYLOAD_TOO_LARGE,
                "text_too_long",
                "a long text is at most 2 MiB; nothing was kept",
            )
        }
        Some("text_has_nul") => {
            return refuse(
                StatusCode::BAD_REQUEST,
                "text_has_nul",
                "a long text has no NUL character; nothing was kept",
            )
        }
        Some(_) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "a long text is 1 byte to 2 MiB",
            )
        }
    }
    let (bytes, chars, lines) = (text.len(), text.chars().count(), text.lines().count());
    let sha256 = sha_hex(text.as_bytes());
    let dir = media_dir(&crate::registry::data_of(&st));
    let words = text.to_owned();
    let d2 = dir.clone();
    let kept = tokio::task::spawn_blocking(move || put_text(&d2, &words))
        .await
        .unwrap_or(Err("internal"));
    if let Ok(id) = &kept {
        prune_after(&st, dir, format!("{id}.{TEXT_EXT}")).await;
    }
    match kept {
        Ok(id) => (
            StatusCode::CREATED,
            Json(json!({
                "media_id": id,
                "kind": "text",
                "bytes": bytes,
                "chars": chars,
                "lines": lines,
                "sha256": sha256,
            })),
        )
            .into_response(),
        Err(_) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the long text was not kept",
        ),
    }
}

// ---- DESIGN-seat-images r0 (9ad07 12-16, Andy 「AI 自己的截圖也要能點擊可看」) ----
//
// A seat puts its own pictures on its thread post as bytes it read itself (`aibd ctl mcp`'s
// `thread_send` reads the files inside the seat's own sandbox): aibd never opens a path a seat
// names (no confused deputy: aibd reads more than a seat may). Each goes through [`put`] as a
// page's does (kind by its bytes, pixels, place and camera out), PNG / JPEG / WebP only.

/// One picture of a seat's at most.
pub const SEAT_IMAGE_MAX: usize = 8 * 1024 * 1024;
/// A post's pictures from a seat at most, in all (in base64 they and a post's longest words,
/// escaped, stay under [`ACT_BODY_MAX`]).
pub const SEAT_IMAGES_TOTAL_MAX: usize = 9 * 1024 * 1024;
/// A seat's own pictures one post carries at most: 4, whatever the page's number (9ad07 12-18:
/// the seat's own pictures stay 4 and 9 MB; the page's number is the person's attachments).
pub const SEAT_IMAGES_MAX: usize = 4;
/// Pictures one seat may put in any [`SEAT_IMAGE_WINDOW_S`].
pub const SEAT_IMAGES_PER_WINDOW: usize = 12;
pub const SEAT_IMAGE_WINDOW_S: u64 = 600;
/// Bytes one seat may put in any [`SEAT_IMAGE_WINDOW_S`] (afb95 r0 N2).
pub const SEAT_BYTES_PER_WINDOW: usize = 36 * 1024 * 1024;
/// The kinds a seat may post (no GIF; SVG is no picture here at all).
pub const SEAT_KINDS: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
/// Past this many bytes in the media folder no seat's picture is kept (afb95 r0 N2: the
/// person's pictures are never pushed out by a seat's; a seat's are never pruned for them).
pub const SEAT_DISK_MAX: u64 = 1024 * 1024 * 1024;

/// afb95 REVIEW-seat-images-r0 M1: a seat's picture is kept only when it reads to its very end
/// and nothing follows it: a PNG's chunks to IEND and no byte after, a JPEG's segments to its
/// scan and its EOI the last two bytes, a WebP's RIFF length its file's and its chunks to the
/// end; an animated WebP is refused. `not_clean` / `animated` (415).
pub fn seat_clean(b: &[u8]) -> Result<(), &'static str> {
    match sniff(b) {
        Some("image/png") => png_reads_to_end(b).then_some(()).ok_or("not_clean"),
        Some("image/jpeg") => jpeg_reads_to_end(b).then_some(()).ok_or("not_clean"),
        Some("image/webp") => {
            let size = b.get(4..8).and_then(|n| <[u8; 4]>::try_from(n).ok());
            let whole = size.is_some_and(|n| {
                usize::try_from(u32::from_le_bytes(n))
                    .ok()
                    .and_then(|n| n.checked_add(8))
                    == Some(b.len())
            });
            let Some(chunks) = webp_chunks(b).filter(|_| whole) else {
                return Err("not_clean");
            };
            if chunks.last().is_some_and(|c| c.2 != b.len()) {
                return Err("not_clean");
            }
            let animated = chunks.iter().any(|(cc, at, _)| {
                cc == b"ANIM"
                    || cc == b"ANMF"
                    || (cc == b"VP8X" && b.get(at + 8).is_some_and(|f| f & 0x02 != 0))
            });
            if animated {
                return Err("animated");
            }
            Ok(())
        }
        // a kind past the SEAT_KINDS check is one this cannot read to its end: not clean (its
        // own word, so the kind check is seen to hold on its own: knives SG1 / SG2)
        _ => Err("not_clean"),
    }
}

fn png_reads_to_end(b: &[u8]) -> bool {
    let mut i = 8usize;
    loop {
        let Some(len) = b
            .get(i..i + 4)
            .and_then(be32)
            .and_then(|n| usize::try_from(n).ok())
        else {
            return false;
        };
        let Some(end) = i.checked_add(12).and_then(|e| e.checked_add(len)) else {
            return false;
        };
        if end > b.len() {
            return false;
        }
        let iend = b.get(i + 4..i + 8) == Some(&b"IEND"[..]);
        i = end;
        if iend {
            return i == b.len();
        }
    }
}

fn jpeg_reads_to_end(b: &[u8]) -> bool {
    let Some((_, scan)) = jpeg_parts(b) else {
        return false;
    };
    // inside the scan an FF is followed by 00 or a restart marker: the first FF D9 is its end
    let eoi = b
        .get(scan..)
        .and_then(|r| r.windows(2).position(|w| w == [0xff, 0xd9]));
    eoi.is_some_and(|at| scan + at + 2 == b.len())
}

/// A seat's `images` of a body: `None` when absent; the pictures' bytes when
/// 1..=[`SEAT_IMAGES_MAX`] base64 strings (never the page's number), each of a kind in
/// [`SEAT_KINDS`], at most [`SEAT_IMAGE_MAX`] and its pixels, [`SEAT_IMAGES_TOTAL_MAX`] in all;
/// else the code it is refused with.
pub fn seat_images(v: Option<&Value>) -> Result<Option<Vec<Vec<u8>>>, &'static str> {
    let Some(v) = v else { return Ok(None) };
    let a = v.as_array().ok_or("images_invalid")?;
    if a.is_empty() || a.len() > SEAT_IMAGES_MAX {
        return Err("images_invalid");
    }
    let mut out = Vec::new();
    let mut total = 0usize;
    for x in a {
        let b64 = x.as_str().ok_or("images_invalid")?;
        if b64.len() > SEAT_IMAGE_MAX / 3 * 4 + 4 {
            return Err("image_too_large");
        }
        let b = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|_| "images_invalid")?;
        if b.len() > SEAT_IMAGE_MAX {
            return Err("image_too_large");
        }
        total += b.len();
        if total > SEAT_IMAGES_TOTAL_MAX {
            return Err("image_too_large");
        }
        if !sniff(&b).is_some_and(|k| SEAT_KINDS.contains(&k)) {
            return Err("not_a_picture");
        }
        if too_big(&b) {
            return Err("too_many_pixels");
        }
        seat_clean(&b)?;
        out.push(b);
    }
    Ok(Some(out))
}

/// Each seat's pictures in the window: when, and how many bytes.
type SeatTimes =
    std::collections::HashMap<String, std::collections::VecDeque<(std::time::Instant, usize)>>;

fn seat_rate() -> &'static std::sync::Mutex<SeatTimes> {
    static R: std::sync::OnceLock<std::sync::Mutex<SeatTimes>> = std::sync::OnceLock::new();
    R.get_or_init(Default::default)
}

/// Take `seat`'s pictures of `sizes` bytes at `now`: false (and nothing taken) past
/// [`SEAT_IMAGES_PER_WINDOW`] pictures or [`SEAT_BYTES_PER_WINDOW`] bytes in the last
/// [`SEAT_IMAGE_WINDOW_S`] (afb95 r0 N2: a count alone lets 576 MB an hour on posts).
pub fn seat_rate_take(seat: &str, sizes: &[usize], now: std::time::Instant) -> bool {
    let window = std::time::Duration::from_secs(SEAT_IMAGE_WINDOW_S);
    let mut g = seat_rate()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let q = g.entry(seat.to_owned()).or_default();
    while q
        .front()
        .is_some_and(|(t, _)| now.duration_since(*t) >= window)
    {
        q.pop_front();
    }
    let bytes: usize = q.iter().map(|(_, n)| n).chain(sizes).sum();
    if q.len() + sizes.len() > SEAT_IMAGES_PER_WINDOW || bytes > SEAT_BYTES_PER_WINDOW {
        return false;
    }
    q.extend(sizes.iter().map(|n| (now, *n)));
    true
}

/// Keep a seat's checked pictures as [`put`] keeps a page's: their ids, in order. All or none
/// (afb95 r0 M3): one not kept takes back those kept before it. Past [`SEAT_DISK_MAX`] in the
/// folder nothing is kept (`image_quota`); a seat's pictures never prune the person's.
pub async fn keep_seat_images(
    st: &AppState,
    list: Vec<Vec<u8>>,
) -> Result<Vec<String>, &'static str> {
    let dir = media_dir(&crate::registry::data_of(st));
    tokio::task::spawn_blocking(move || {
        if folder_bytes(&dir) > SEAT_DISK_MAX {
            return Err("image_quota");
        }
        let mut kept: Vec<String> = Vec::new();
        for b in &list {
            match put(&dir, b, None) {
                Ok((id, _)) => kept.push(id),
                Err(e) => {
                    forget_in(&dir, &kept);
                    return Err(e);
                }
            }
        }
        Ok(kept)
    })
    .await
    .unwrap_or(Err("internal"))
}

/// Take back a seat's pictures kept for a post that was not written (afb95 r0 M3).
pub async fn forget_seat_images(st: &AppState, ids: Vec<String>) {
    let dir = media_dir(&crate::registry::data_of(st));
    let _ = tokio::task::spawn_blocking(move || forget_in(&dir, &ids)).await;
}

fn forget_in(dir: &Path, ids: &[String]) {
    for id in ids {
        if let Some((file, _)) = find(dir, id) {
            let _ = std::fs::remove_file(dir.join(file));
        }
    }
}

/// The bytes of the plain files in `dir` (none read: 0).
fn folder_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.metadata().ok())
                .filter(std::fs::Metadata::is_file)
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

/// A seat's pictures refused, by its code.
pub fn seat_images_refused(code: &str) -> Response {
    match code {
        "image_too_large" => refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "image_too_large",
            "a seat's picture is at most 8 MB, 9 MB in all",
        ),
        "not_a_picture" => refuse(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "not_a_picture",
            "a seat's picture is PNG, JPEG or WebP",
        ),
        "too_many_pixels" => refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_many_pixels",
            "a picture is at most 32768 pixels a side and 100 million in all",
        ),
        c @ ("not_clean" | "animated") => refuse(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            c,
            "a seat's picture reads to its very end with nothing after it, and does not move",
        ),
        "image_quota" => refuse(
            StatusCode::INSUFFICIENT_STORAGE,
            "image_quota",
            "aibd keeps no more of the seats' pictures now; the person's are kept as before",
        ),
        "image_rate" => refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "image_rate",
            "a seat puts at most 12 pictures in any 10 minutes",
        ),
        "internal" => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the picture was not kept",
        ),
        _ => refuse(
            StatusCode::BAD_REQUEST,
            "images_invalid",
            "images are a seat's own pictures: 1 to 4 base64 strings, never with media",
        ),
    }
}

/// `aibd ctl mcp`'s `thread_send`, inside the seat's own process: a picture file the seat names,
/// a plain file (never through a link) of at most [`SEAT_IMAGE_MAX`].
pub fn read_seat_image(p: &Path) -> Result<Vec<u8>, String> {
    let b = read_plain(p).map_err(|e| format!("{}: {e}", p.display()))?;
    if b.len() > SEAT_IMAGE_MAX {
        return Err(format!("{}: a picture is at most 8 MB", p.display()));
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::collections::HashSet;

    /// A PNG of `w` × `h` with an IHDR, one text chunk saying `GPS`, and IEND.
    fn png_with_text(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        let chunk = |b: &mut Vec<u8>, kind: &[u8], data: &[u8]| {
            b.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
            b.extend_from_slice(kind);
            b.extend_from_slice(data);
            b.extend_from_slice(&[0, 0, 0, 0]);
        };
        let mut ihdr = w.to_be_bytes().to_vec();
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut b, b"IHDR", &ihdr);
        chunk(&mut b, b"tEXt", b"GPS\0 25.03N");
        chunk(&mut b, b"IDAT", b"pixels");
        chunk(&mut b, b"IEND", b"");
        b
    }

    /// 9ad07 12-16 condition E: what may say where or by what a picture was taken is taken out
    /// of a JPEG, a PNG and a WebP, the rest kept byte for byte; one whose parts do not read is
    /// kept as it is.
    #[test]
    fn a_pictures_place_and_camera_are_taken_out_and_the_rest_kept() {
        // JPEG: SOI, APP0, APP1 (Exif), SOF0 (3 × 2), SOS, its scan, EOI
        let mut jpg = vec![0xff, 0xd8];
        jpg.extend_from_slice(&[0xff, 0xe0, 0x00, 0x06, b'J', b'F', b'I', b'F']);
        jpg.extend_from_slice(&[
            0xff, 0xe1, 0x00, 0x0a, b'E', b'x', b'i', b'f', 0, 0, b'G', b'P',
        ]);
        jpg.extend_from_slice(&[0xff, 0xc0, 0x00, 0x0b, 8, 0, 2, 0, 3, 1, 1, 0x11, 0]);
        jpg.extend_from_slice(&[0xff, 0xda, 0x00, 0x02, 0x12, 0x34, 0xff, 0xd9]);
        assert_eq!(size_of(&jpg), Some((3, 2)), "reason: jpeg_size");
        let out = without_meta(&jpg).into_owned();
        assert!(!out.windows(4).any(|w| w == b"Exif"), "reason: exif_kept");
        let mut want = jpg[..10].to_vec();
        want.extend_from_slice(&jpg[22..]);
        assert_eq!(out, want, "reason: jpeg_rest_changed");

        let png = png_with_text(4, 5);
        assert_eq!(size_of(&png), Some((4, 5)), "reason: png_size");
        let out = without_meta(&png).into_owned();
        assert!(
            !out.windows(3).any(|w| w == b"GPS"),
            "reason: png_text_kept"
        );
        assert!(
            out.windows(4).any(|w| w == b"IDAT"),
            "reason: png_pixels_gone"
        );
        assert_eq!(out.len(), png.len() - 23, "reason: png_rest_changed");

        // WebP: VP8X saying EXIF (0x08), its EXIF chunk (odd: one pad byte)
        let mut webp = b"RIFF\0\0\0\0WEBP".to_vec();
        webp.extend_from_slice(b"VP8X");
        webp.extend_from_slice(&10u32.to_le_bytes());
        webp.extend_from_slice(&[0x08, 0, 0, 0, 6, 0, 0, 7, 0, 0]);
        webp.extend_from_slice(b"EXIF");
        webp.extend_from_slice(&3u32.to_le_bytes());
        webp.extend_from_slice(b"GPS\0");
        let n = u32::try_from(webp.len() - 8).unwrap();
        webp[4..8].copy_from_slice(&n.to_le_bytes());
        assert_eq!(size_of(&webp), Some((7, 8)), "reason: webp_size");
        let out = without_meta(&webp).into_owned();
        assert_eq!(out.len(), 30, "reason: webp_exif_kept");
        assert_eq!(out[20], 0, "reason: webp_flag_kept");
        assert_eq!(out[4..8], 22u32.to_le_bytes(), "reason: webp_riff_size");

        // parts that do not read, a GIF, one with nothing to take: as they are
        for b in [
            self::png(16),
            b"GIF89a\x01\x00\x01\x00".to_vec(),
            out.clone(),
        ] {
            assert!(
                matches!(without_meta(&b), std::borrow::Cow::Borrowed(x) if x == &b[..]),
                "reason: changed_what_had_none"
            );
        }
    }

    /// afb95 REVIEW-batch-1216 N1: a GIF's XMP (an application extension) and comment go, its
    /// loop count (NETSCAPE2.0), screen, frame and pixels stay byte for byte.
    #[test]
    fn a_gifs_xmp_and_comment_go_and_its_loop_count_stays() {
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[3, 0, 2, 0, 0x80, 0, 0]); // 3 x 2, a table of 2 colours
        gif.extend_from_slice(&[0, 0, 0, 255, 255, 255]);
        let looped = [b"\x21\xff\x0bNETSCAPE2.0".as_slice(), &[3, 1, 0, 0, 0]].concat();
        gif.extend_from_slice(&looped);
        let xmp = [b"\x21\xff\x0bXMP DataXMP".as_slice(), b"\x05GPS!!\x00"].concat();
        gif.extend_from_slice(&xmp);
        gif.extend_from_slice(b"\x21\xfe\x03GPS\x00");
        let frame = [
            b"\x21\xf9\x04\x00\x00\x00\x00\x00".as_slice(),
            &[0x2c, 0, 0, 0, 0, 3, 0, 2, 0, 0],
            &[2, 2, 0x44, 0x01, 0],
        ]
        .concat();
        gif.extend_from_slice(&frame);
        gif.push(0x3b);
        assert_eq!(size_of(&gif), Some((3, 2)), "reason: gif_size");
        let out = without_meta(&gif).into_owned();
        assert!(!out.windows(3).any(|w| w == b"GPS"), "reason: gif_xmp_kept");
        assert!(!out.windows(3).any(|w| w == b"XMP"), "reason: gif_xmp_kept");
        assert_eq!(
            out,
            [&gif[..19], &looped[..], &frame[..], &[0x3b]].concat(),
            "reason: gif_rest_changed"
        );
        // one with only its loop count: as it is
        let plain = [&gif[..19], &looped[..], &frame[..], &[0x3b]].concat();
        assert!(
            matches!(without_meta(&plain), std::borrow::Cow::Borrowed(_)),
            "reason: gif_loop_dropped"
        );
        // blocks that do not read to the trailer: as it is, and said kept
        let cut = &gif[..gif.len() - 3];
        assert!(matches!(without_meta(cut), std::borrow::Cow::Borrowed(_)));
        assert!(strip_meta(cut).1, "reason: unread_not_said");
        assert!(!strip_meta(&plain).1, "reason: read_said_kept");
        assert!(!strip_meta(&gif).1, "reason: read_said_kept");
        // N1a: what follows the trailer goes
        let tail = [&plain[..], b"GPS 25.03N"].concat();
        assert_eq!(
            without_meta(&tail).into_owned(),
            plain,
            "reason: gif_tail_kept"
        );
        // N1b: a NETSCAPE2.0 with more than its loop count goes
        let fat = [
            b"\x21\xff\x0bNETSCAPE2.0".as_slice(),
            &[3, 1, 0, 0, 4, 0x47, 0x50, 0x53, 0x21, 0],
        ]
        .concat();
        let odd = [&gif[..19], &fat[..], &frame[..], &[0x3b]].concat();
        assert_eq!(
            without_meta(&odd).into_owned(),
            [&gif[..19], &frame[..], &[0x3b]].concat(),
            "reason: gif_fat_loop_kept"
        );
        // N1c: a plain text extension goes
        let text = [&b"\x21\x01\x0c"[..], &[0; 12], b"\x03GPS\x00"].concat();
        let said = [&plain[..19], &text[..], &plain[19..]].concat();
        assert_eq!(
            without_meta(&said).into_owned(),
            plain,
            "reason: gif_text_kept"
        );
    }

    /// After a PNG's IEND nothing is carried (it may be anything).
    #[test]
    fn what_follows_a_pngs_end_goes() {
        // a PNG that reads, without text
        let p = without_meta(&png_with_text(4, 5)).into_owned();
        let tail = [&p[..], b"GPS 25.03N"].concat();
        assert_eq!(without_meta(&tail).into_owned(), p, "reason: png_tail_kept");
        assert!(matches!(without_meta(&p), std::borrow::Cow::Borrowed(_)));
        assert!(!strip_meta(&p).1, "reason: read_said_kept");
        assert!(strip_meta(&p[..p.len() - 4]).1, "reason: unread_not_said");
    }

    /// A picture kept before its place was taken out at the door is read back without it.
    #[test]
    fn a_picture_kept_before_is_read_back_without_its_place() {
        let d = tempfile::tempdir().unwrap();
        let id = "md_00000000000000b1";
        std::fs::write(d.path().join(format!("{id}.png")), png_with_text(4, 5)).unwrap();
        let (kind, b) = read_bytes(d.path(), id).unwrap();
        assert_eq!(kind, "image/png");
        assert!(!b.windows(3).any(|w| w == b"GPS"), "reason: old_place_read");
        assert!(
            b.windows(4).any(|w| w == b"IDAT"),
            "reason: old_pixels_gone"
        );
    }

    /// A picture whose header says more than 32768 a side or 100 million pixels is refused; a
    /// header that does not read is not refused for it.
    #[test]
    fn a_picture_too_many_pixels_is_refused() {
        let d = tempfile::tempdir().unwrap();
        assert!(
            !too_big(&png_with_text(5120, 2880)),
            "reason: screenshot_refused"
        );
        assert!(
            too_big(&png_with_text(SIDE_MAX + 1, 1)),
            "reason: side_taken"
        );
        assert!(
            too_big(&png_with_text(10_001, 10_000)),
            "reason: pixels_taken"
        );
        assert!(
            too_big(b"GIF89a\xff\xff\xff\xff"),
            "reason: gif_pixels_taken"
        );
        assert!(!too_big(&png(16)), "reason: unread_header_refused");
        assert_eq!(
            put(d.path(), &png_with_text(SIDE_MAX + 1, 1), None),
            Err("too_many_pixels")
        );
        // the one kept has no text chunk
        let (id, _) = put(d.path(), &png_with_text(4, 5), None).unwrap();
        let (_, kept) = find(d.path(), &id).unwrap();
        assert!(
            !kept.windows(3).any(|w| w == b"GPS"),
            "reason: kept_with_place"
        );
    }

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
        let (none, now) = (HashSet::new(), std::time::SystemTime::now());
        prune(dir, &names[0], &none, now, 3, 1000);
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
        prune(dir, &names[0], &none, now, 10, 25);
        assert_eq!(
            left(dir),
            vec![names[0].clone(), names[4].clone(), "other.txt".into()],
            "reason: bytes_limit"
        );
        // within both: nothing goes
        prune(dir, &names[0], &none, now, 2, 20);
        assert_eq!(left(dir).len(), 3, "reason: within_limits");
    }

    /// 9ad07 12-16 condition E: a picture on a post is never pruned, however old and however
    /// far past the limits, nor counted; one kept within the hour stays too; the rest go.
    #[test]
    fn a_picture_on_a_post_or_kept_within_the_hour_is_never_pruned() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let now = std::time::SystemTime::now();
        let old = now - std::time::Duration::from_secs(YOUNG_SECS + 60);
        let young = now - std::time::Duration::from_secs(YOUNG_SECS - 60);
        let mk = |n: &str, when: std::time::SystemTime| {
            let f = std::fs::File::create(dir.join(n)).unwrap();
            f.set_len(10).unwrap();
            f.set_modified(when).unwrap();
        };
        let (posted, loose, fresh, kept) = (
            "md_00000000000000a1",
            "md_00000000000000a2",
            "md_00000000000000a3",
            "md_00000000000000a4",
        );
        mk(
            &format!("{posted}.png"),
            old - std::time::Duration::from_secs(60),
        );
        mk(&format!("{loose}.png"), old);
        mk(&format!("{fresh}.png"), young);
        mk(&format!("{kept}.png"), now);
        let held: HashSet<String> = [posted.to_owned()].into();
        // nothing but the one just kept fits: the posted and the fresh stay, the loose goes
        prune(dir, &format!("{kept}.png"), &held, now, 1, 1000);
        let mut left: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            vec![
                format!("{posted}.png"),
                format!("{fresh}.png"),
                format!("{kept}.png")
            ],
            "reason: posted_or_fresh_pruned"
        );
        // the posted one is not counted: with room for two, the fresh one is not pushed out
        prune(dir, &format!("{kept}.png"), &held, now, 2, 1000);
        assert_eq!(
            std::fs::read_dir(dir).unwrap().count(),
            3,
            "reason: posted_counted"
        );
        // once its post is gone (held no more) and it is old, it goes
        prune(dir, &format!("{kept}.png"), &HashSet::new(), now, 2, 1000);
        assert!(
            !dir.join(format!("{posted}.png")).exists(),
            "reason: unposted_kept"
        );
    }

    #[test]
    fn media_is_one_to_four_of_aibds_names() {
        let ok = "md_0123456789abcdef";
        assert_eq!(attach_ids(None), Ok(None));
        assert_eq!(
            attach_ids(Some(&json!([ok]))),
            Ok(Some(vec![ok.to_owned()]))
        );
        // the ceiling, 12, whatever the page's number (held before this: attach_limit)
        let twelve = Value::Array(vec![json!(ok); 12]);
        assert_eq!(
            attach_ids(Some(&twelve)).map(|v| v.map(|v| v.len())),
            Ok(Some(12))
        );
        for bad in [
            json!([]),
            Value::Array(vec![json!(ok); 13]),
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
        let into = AttachDir::open(&seat, ATTACH_DIR).unwrap();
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
        let into = AttachDir::open(&seat, ATTACH_DIR).unwrap();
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
        junction_above_pointed_elsewhere_is_caught(ATTACH_DIR, "md_0123456789abcdef.png");
    }

    /// 18992 REVIEW #971 M1 (Windows): the same for 附件, where long texts go.
    #[cfg(windows)]
    #[test]
    fn on_windows_a_junction_above_a_seats_attachments_is_caught_by_the_final_path() {
        junction_above_pointed_elsewhere_is_caught(TEXT_DIR, "md_0123456789abcdef.txt");
    }

    #[cfg(windows)]
    fn junction_above_pointed_elsewhere_is_caught(dir_name: &str, name: &str) {
        let d = tempfile::tempdir().unwrap();
        let p0 = d.path().join("p0");
        let q = d.path().join("q");
        std::fs::create_dir_all(p0.join("seat")).unwrap();
        std::fs::create_dir_all(q.join("seat").join(dir_name)).unwrap();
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
        let into_q = q.join("seat").join(dir_name);
        // pointed elsewhere after 附圖 was opened: each file is checked
        let into = AttachDir::open(&seat, dir_name).unwrap();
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
        assert!(!p0.join("seat").join(dir_name).join(name).exists());
        std::fs::write(into_q.join(name), png(1)).unwrap();
        assert!(into.read(name).is_err(), "reason: read_not_checked");
        std::fs::remove_file(into_q.join(name)).unwrap();
        drop(into);
        // pointed elsewhere while it is opened (the seat's folder held, 附圖 not yet): refused
        std::fs::remove_dir(&p).unwrap();
        aib_sys::winlink::junction(&p, &p0_abs).unwrap();
        assert!(
            AttachDir::open_then(&seat, dir_name, repoint).is_err(),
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

    const SECRET: &str = "TOKEN-長文-不該出現";

    fn files_in(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    // macOS: folders::ensure marks the folder for Spotlight (.metadata_never_index)
                    .filter(|n| !n.starts_with('.'))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    /// LP1 LP2 LP3 (B42): a long text is kept whole under aibd's name (never a word of it),
    /// 1 byte to 2 MiB, no NUL; a refused one leaves nothing; the folder is 0700, the file 0600.
    #[test]
    fn a_long_text_is_kept_whole_under_aibds_name_up_to_two_mib_without_nul() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("media");
        let text = format!("第一行 {SECRET}\n第二行\r\n");
        let id = put_text(&dir, &text).unwrap();
        assert!(id_ok(&id), "{id}");
        assert_eq!(files_in(&dir), vec![format!("{id}.txt")], "reason: name");
        assert!(
            files_in(&dir).iter().all(|f| !f.contains("TOKEN")),
            "reason: words_in_name"
        );
        let file = dir.join(format!("{id}.txt"));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            text,
            "reason: changed"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let f = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(f & 0o777, 0o600, "reason: file_mode");
            let m = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(m & 0o777, 0o700, "reason: folder_mode");
        }
        assert_eq!(find_text(&dir, &id), Some((format!("{id}.txt"), text)));
        // a picture's id is no text and a text's id is no picture
        let (pic, _) = put(&dir, &png(4), None).unwrap();
        assert_eq!(find_text(&dir, &pic), None, "reason: picture_as_text");
        assert_eq!(find(&dir, &id), None, "reason: text_as_picture");

        let before = files_in(&dir);
        assert_eq!(put_text(&dir, ""), Err("empty"));
        assert_eq!(put_text(&dir, "a\0b"), Err("text_has_nul"));
        assert_eq!(
            put_text(&dir, &"字".repeat(TEXT_MAX / 3 + 1)),
            Err("text_too_long")
        );
        assert_eq!(files_in(&dir), before, "reason: refused_but_kept");
        // exactly 2 MiB: kept; one byte more: not
        let edge = "a".repeat(TEXT_MAX);
        let eid = put_text(&dir, &edge).unwrap();
        assert_eq!(find_text(&dir, &eid).map(|x| x.1.len()), Some(TEXT_MAX));
        assert_eq!(
            put_text(&dir, &"a".repeat(TEXT_MAX + 1)),
            Err("text_too_long")
        );
        // a kept file that has since come to hold a NUL is not handed on
        std::fs::write(&file, b"x\0y").unwrap();
        assert_eq!(find_text(&dir, &id), None, "reason: nul_handed_on");
    }

    /// The long texts count with the pictures against the limits; the one just kept stays.
    #[test]
    fn long_texts_go_with_the_pictures_past_the_limits() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("media");
        let a = put_text(&dir, "一").unwrap();
        let (p, _) = put(&dir, &png(2), None).unwrap();
        let b = put_text(&dir, "二").unwrap();
        // an hour on: none is young any more
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(YOUNG_SECS + 60);
        prune(
            &dir,
            &format!("{b}.txt"),
            &HashSet::new(),
            later,
            2,
            KEEP_BYTES,
        );
        let left = files_in(&dir);
        assert_eq!(left.len(), 2, "reason: texts_not_counted {left:?}");
        assert!(left.contains(&format!("{b}.txt")), "reason: just_kept_gone");
        assert!(
            !(left.contains(&format!("{a}.txt")) && left.contains(&format!("{p}.png"))),
            "{left:?}"
        );
    }

    /// LP4 LP7 (B42): a long text goes to the seat's 附件/ (git kept out), a picture to 附圖/;
    /// never through a link, never over another file; one missing sends nothing.
    #[test]
    fn a_long_text_goes_to_the_seats_attachments_and_a_picture_to_its_pictures() {
        let d = tempfile::tempdir().unwrap();
        let media = d.path().join("media");
        let text = format!("{SECRET}\n二\n");
        let t = put_text(&media, &text).unwrap();
        let (p, _) = put(&media, &png(3), None).unwrap();
        let seat = d.path().join("seat");
        std::fs::create_dir(&seat).unwrap();
        let got = attach_all(&media, &seat, &[t.clone(), p.clone()]).unwrap();
        let tpath = seat.join(TEXT_DIR).join(format!("{t}.txt"));
        assert_eq!(
            got,
            Attached {
                texts: vec![TextCopy {
                    path: tpath.clone(),
                    chars: text.chars().count(),
                    sha16: sha_hex(text.as_bytes())[..16].to_owned(),
                }],
                pictures: vec![seat.join(ATTACH_DIR).join(format!("{p}.png"))],
            }
        );
        assert_eq!(
            std::fs::read_to_string(&tpath).unwrap(),
            text,
            "reason: copy_differs"
        );
        assert_eq!(
            std::fs::read_to_string(seat.join(TEXT_DIR).join(".gitignore")).unwrap(),
            IGNORE_ALL,
            "reason: git_not_kept_out"
        );
        assert!(
            !seat.join(ATTACH_DIR).join(format!("{t}.txt")).exists(),
            "reason: text_in_pictures"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(&tpath).unwrap().permissions().mode();
            assert_eq!(m & 0o777, 0o600, "reason: copy_mode");
        }
        // again: the same file is fine; another file under that name is not overwritten
        assert_eq!(
            attach_all(&media, &seat, std::slice::from_ref(&t))
                .unwrap()
                .texts
                .len(),
            1
        );
        std::fs::write(&tpath, "changed").unwrap();
        assert_eq!(
            attach_all(&media, &seat, std::slice::from_ref(&t)),
            Err("seat_folder")
        );
        assert_eq!(std::fs::read_to_string(&tpath).unwrap(), "changed");
        // one missing: nothing copied at all
        let fresh = d.path().join("fresh");
        std::fs::create_dir(&fresh).unwrap();
        let missing = "md_ffffffffffffffff".to_owned();
        assert_eq!(
            attach_all(&media, &fresh, &[t.clone(), missing]),
            Err("not_found")
        );
        assert!(
            files_in(&fresh).is_empty(),
            "reason: copied_before_all_found"
        );
        #[cfg(unix)]
        {
            // the seat's 附件 a link: refused, nothing written where it points
            let away = d.path().join("away");
            std::fs::create_dir(&away).unwrap();
            let linked = d.path().join("linked");
            std::fs::create_dir(&linked).unwrap();
            std::os::unix::fs::symlink(&away, linked.join(TEXT_DIR)).unwrap();
            assert_eq!(
                attach_all(&media, &linked, std::slice::from_ref(&t)),
                Err("seat_folder")
            );
            assert!(files_in(&away).is_empty(), "reason: written_through");
        }
    }

    /// LP5 (B42): the seat is told a long text's length, SHA-256's first 16 hex and path, never
    /// a word of it; pictures alone are told as before.
    #[test]
    fn a_seat_is_told_a_long_texts_length_sha_and_path_never_its_words() {
        let t = |p: &str, n: usize| TextCopy {
            path: PathBuf::from(p),
            chars: n,
            sha16: "0123456789abcdef".into(),
        };
        let pics = vec![PathBuf::from("/s/附圖/a.png")];
        let only = Attached {
            texts: vec![t("/s/附件/md_1.txt", 30000), t("/s/附件/md_2.txt", 5)],
            pictures: vec![],
        };
        assert_eq!(
            with_attachments("看", &only),
            "看\n\n[附件] 長文 30000 字 · sha 0123456789abcdef\n/s/附件/md_1.txt\n\
             [附件] 長文 5 字 · sha 0123456789abcdef\n/s/附件/md_2.txt"
        );
        let both = Attached {
            texts: vec![t("/s/附件/md_1.txt", 7)],
            pictures: pics.clone(),
        };
        assert_eq!(
            with_attachments("", &both),
            "\n\n[附件] 長文 7 字 · sha 0123456789abcdef\n/s/附件/md_1.txt\n[附圖]\n/s/附圖/a.png"
        );
        let none = Attached {
            texts: vec![],
            pictures: pics.clone(),
        };
        assert_eq!(with_attachments("看", &none), with_pictures("看", &pics));
    }

    /// A PNG of `n` bytes in all: IHDR 4 × 5, one IDAT, IEND (lengths right, CRCs zero).
    fn png_sized(n: usize) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        let chunk = |b: &mut Vec<u8>, kind: &[u8], data: &[u8]| {
            b.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
            b.extend_from_slice(kind);
            b.extend_from_slice(data);
            b.extend_from_slice(&[0, 0, 0, 0]);
        };
        chunk(&mut b, b"IHDR", &[0, 0, 0, 4, 0, 0, 0, 5, 8, 6, 0, 0, 0]);
        chunk(&mut b, b"IDAT", &vec![7; n - 57]);
        chunk(&mut b, b"IEND", b"");
        assert_eq!(b.len(), n);
        b
    }

    /// SOI, APP0, SOF0 (3 × 2), SOS, its scan, EOI.
    fn jpeg_small() -> Vec<u8> {
        [
            &b"\xff\xd8\xff\xe0\x00\x04\x00\x00"[..],
            b"\xff\xc0\x00\x0b\x08\x00\x02\x00\x03\x01\x01\x11\x00",
            b"\xff\xda\x00\x08\x01\x01\x00\x00\x3f\x00",
            b"\x12\x34\xff\x00\x56",
            b"\xff\xd9",
        ]
        .concat()
    }

    /// RIFF … WEBP with `chunks`, its RIFF length its own.
    fn webp_of(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut body = b"WEBP".to_vec();
        for (cc, data) in chunks {
            body.extend_from_slice(*cc);
            body.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
            body.extend_from_slice(data);
            if data.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut b = b"RIFF".to_vec();
        b.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        b.extend_from_slice(&body);
        b
    }

    /// DESIGN-seat-images r0: a seat's `images` are 1 to 4 base64 pictures of a kind it may post,
    /// each at most SEAT_IMAGE_MAX, SEAT_IMAGES_TOTAL_MAX in all; and its rate.
    #[test]
    fn a_seats_images_are_checked_before_anything_is_kept() {
        let png = png_with_text(4, 5);
        let enc = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let one = json!([enc(&png)]);
        assert_eq!(seat_images(Some(&one)).unwrap().unwrap(), vec![png.clone()]);
        // a seat's own: 4, whatever the page's number
        assert_eq!(
            seat_images(Some(&json!(vec![enc(&png); 4]))).map(|v| v.map(|v| v.len())),
            Ok(Some(4)),
            "reason: four_refused"
        );
        assert_eq!(seat_images(None), Ok(None));
        let gif = b"GIF89a\x04\x00\x05\x00\x00\x00\x00;".to_vec();
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec();
        for (v, code) in [
            (json!([enc(&gif)]), "not_a_picture"),
            (json!([enc(&svg)]), "not_a_picture"),
            (json!(vec![enc(&png); 5]), "images_invalid"),
            (json!([]), "images_invalid"),
            (json!("x"), "images_invalid"),
            (json!([7]), "images_invalid"),
            (json!([enc(&png_with_text(40_000, 4))]), "too_many_pixels"),
        ] {
            assert_eq!(seat_images(Some(&v)), Err(code), "{v}");
        }
        let at_max = png_sized(SEAT_IMAGE_MAX);
        assert!(
            seat_images(Some(&json!([enc(&at_max)]))).is_ok(),
            "reason: max_refused"
        );
        let over = png_sized(SEAT_IMAGE_MAX + 1);
        assert_eq!(
            seat_images(Some(&json!([enc(&over)]))),
            Err("image_too_large")
        );
        let half = png_sized(SEAT_IMAGES_TOTAL_MAX / 2 + 1);
        assert_eq!(
            seat_images(Some(&json!([enc(&half), enc(&half)]))),
            Err("image_too_large"),
            "reason: total_not_counted"
        );
        let under = png_sized(SEAT_IMAGES_TOTAL_MAX / 2);
        assert!(seat_images(Some(&json!([enc(&under), enc(&under)]))).is_ok());
    }

    /// afb95 REVIEW-seat-images-r0 M1: a seat's picture reads to its very end with nothing after
    /// it, and does not move; the third of three bad: the whole list refused.
    #[test]
    fn a_seats_picture_that_does_not_read_to_its_end_or_moves_is_refused() {
        let enc = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let png = png_with_text(4, 5);
        assert_eq!(seat_clean(&png), Ok(()));
        let jpg = jpeg_small();
        assert_eq!(seat_clean(&jpg), Ok(()));
        let vp8l = webp_of(&[(b"VP8L", b"\x2f\x03\x00\x00\x00\x00".to_vec())]);
        assert_eq!(seat_clean(&vp8l), Ok(()));
        let tail = |b: &[u8]| [b, b"<script>"].concat();
        let mut cut = png.clone();
        cut.truncate(png.len() - 6);
        let mut riff = vp8l.clone();
        riff[4] = riff[4].wrapping_add(2);
        let mut vp8x = vec![0x02, 0, 0, 0];
        vp8x.extend_from_slice(&[3, 0, 0, 4, 0, 0]);
        let moving = webp_of(&[
            (b"VP8X", vp8x),
            (b"ANIM", vec![0; 6]),
            (b"ANMF", vec![0; 16]),
        ]);
        let mut flag_only = vec![0x02, 0, 0, 0];
        flag_only.extend_from_slice(&[3, 0, 0, 4, 0, 0]);
        let flagged = webp_of(&[(b"VP8X", flag_only), (b"VP8L", vec![0x2f, 3, 0, 0, 0, 0])]);
        for (b, code, why) in [
            (tail(&png), "not_clean", "png_tail"),
            (tail(&jpg), "not_clean", "jpeg_tail"),
            (cut, "not_clean", "png_cut"),
            (riff, "not_clean", "riff_length"),
            (tail(&vp8l), "not_clean", "webp_tail"),
            (moving, "animated", "anim_chunks"),
            (flagged, "animated", "anim_flag"),
        ] {
            assert_eq!(seat_clean(&b), Err(code), "reason: {why}");
            // the third of three: the whole list refused
            let v = json!([enc(&png), enc(&png), enc(&b)]);
            assert_eq!(seat_images(Some(&v)), Err(code), "reason: third_{why}");
        }
    }

    #[test]
    fn a_seat_puts_at_most_twelve_pictures_in_ten_minutes() {
        let t0 = std::time::Instant::now();
        let seat = "seat:rate_t1";
        assert!(seat_rate_take(seat, &[1; 4], t0));
        assert!(seat_rate_take(seat, &[1; 8], t0));
        assert!(!seat_rate_take(seat, &[1], t0), "reason: rate_not_kept");
        assert!(
            seat_rate_take("seat:rate_t2", &[1], t0),
            "reason: rate_shared"
        );
        let later = t0 + std::time::Duration::from_secs(SEAT_IMAGE_WINDOW_S);
        assert!(
            seat_rate_take(seat, &[1; 12], later),
            "reason: window_not_moving"
        );
        assert!(!seat_rate_take(seat, &[1], later));
        // and at most SEAT_BYTES_PER_WINDOW bytes, whatever the count
        let big = "seat:rate_t3";
        let third = SEAT_BYTES_PER_WINDOW / 3;
        assert!(seat_rate_take(big, &[third, third], t0));
        assert!(seat_rate_take(big, &[third], t0));
        assert!(!seat_rate_take(big, &[3], t0), "reason: bytes_not_kept");
        assert!(
            seat_rate_take(big, &[third], later),
            "reason: bytes_window_not_moving"
        );
    }
}
