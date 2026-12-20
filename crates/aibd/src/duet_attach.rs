//! §6.14 Claude Duet (bot) seats' attachments (Andy 12-20 16:47 「照這個做」): a picture or a
//! file the person posts to a bot seat goes into one folder the person syncs with their cloud
//! drive, beside the library ([`ATTACH_NAME`]: a preview's library copy is rebuilt every start,
//! this folder stays), under the seat's id. The letter the mailbox posts names each one in a
//! line of its own: its place under that folder, size, the first 8 hex of its SHA-256 and its
//! type ([`letter_files`]), never a path on this computer. aibd opens, unpacks or plays none of
//! them: the bot downloads what it needs from the drive itself.
//!
//! Kept [`KEEP_SECS`]; past [`TOTAL_MAX`] in all, the oldest go first ([`sweep`], once an hour
//! from the mailbox's timer).

use std::path::{Path, PathBuf};

/// The folder's name, beside the library.
pub const ATTACH_NAME: &str = "Bot 附件";
/// How long an attachment is kept (14 days).
pub const KEEP_SECS: u64 = 14 * 24 * 3600;
/// All attachments together, at most (5 GiB); past it the oldest go.
pub const TOTAL_MAX: u64 = 5 << 30;
/// How often [`sweep`] runs at most.
pub const SWEEP_EVERY: i64 = 3600;
/// Folders and files looked at by a sweep, at most.
const WALK_MAX: usize = 50_000;

/// The attachments folder: beside the library; none when there is no library.
pub fn root() -> Option<PathBuf> {
    root_beside(&crate::brain_note::library().ok()?)
}

/// [`root`] for the library at `library`.
pub fn root_beside(library: &Path) -> Option<PathBuf> {
    library.parent().map(|p| p.join(ATTACH_NAME))
}

/// Where a bot seat's attachments go (`<root>/<seat_id>`), made (private) when missing.
pub fn seat_folder(seat_id: &str) -> Option<PathBuf> {
    let r = root()?;
    folder_under(&r, seat_id)
}

/// [`seat_folder`] under `root`: the seat id must be a plain name.
pub fn folder_under(root: &Path, seat_id: &str) -> Option<PathBuf> {
    let ok = !seat_id.is_empty()
        && seat_id.len() <= 64
        && seat_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !ok {
        return None;
    }
    let d = root.join(seat_id);
    for p in [root, d.as_path()] {
        match std::fs::symlink_metadata(p) {
            Ok(m) if m.file_type().is_dir() => {}
            Ok(_) => return None, // a link or a file there: not ours
            Err(_) => crate::platform::create_private_dir(p).ok()?,
        }
    }
    Some(d)
}

/// The type of a kind word aibd gave a file ([`crate::attach_file::kind_of`]).
pub fn mime_of(kind: &str) -> &'static str {
    match kind {
        "PDF" => "application/pdf",
        "ZIP" => "application/zip",
        "GZIP" => "application/gzip",
        "7Z" => "application/x-7z-compressed",
        "RAR" => "application/vnd.rar",
        "影片 MOV" => "video/quicktime",
        "影片 MP4" => "video/mp4",
        "影片 WebM/MKV" => "video/webm",
        "影片 AVI" => "video/x-msvideo",
        "音訊 M4A" => "audio/mp4",
        "音訊 WAV" => "audio/wav",
        "音訊 MP3" => "audio/mpeg",
        "音訊 FLAC" => "audio/flac",
        "音訊 OGG" => "audio/ogg",
        "圖 WebP" => "image/webp",
        "圖 PNG" => "image/png",
        "圖 JPEG" => "image/jpeg",
        "圖 GIF" => "image/gif",
        "文字" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// One file's line in a letter, or `None` when it is not a plain file.
fn file_line(root: &Path, p: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let m = std::fs::symlink_metadata(p).ok()?;
    if !m.file_type().is_file() {
        return None;
    }
    let rel = p.strip_prefix(root.parent().unwrap_or(root)).ok()?;
    let mut f = std::fs::File::open(p).ok()?;
    let (mut sha, mut buf, mut head) = (Sha256::new(), vec![0u8; 1 << 20], Vec::new());
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        if head.len() < 16 {
            head.extend_from_slice(&buf[..n.min(16 - head.len())]);
        }
        sha.update(&buf[..n]);
    }
    let hex: String = sha
        .finalize()
        .iter()
        .take(4)
        .map(|x| format!("{x:02x}"))
        .collect();
    let (kind, _) = crate::attach_file::kind_of(&head);
    let rel = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    Some(format!(
        "[附件] {rel} · {} · sha {hex} · {}",
        crate::attach_file::size_words(m.len()),
        mime_of(kind)
    ))
}

/// A row's words as the letter says them: each line that is a path under `root` becomes the
/// file's line ([`file_line`]); the `[附圖]` and `[附件] 「…」` lines aibd put before such paths
/// go (the letter's line says it all). A path that is not a file there stays out.
pub fn letter_files(text: &str, root: &Path) -> String {
    let under = |l: &str| {
        let t = l.trim();
        !t.is_empty() && Path::new(t).is_absolute() && Path::new(t).starts_with(root)
    };
    let lines: Vec<&str> = text.split('\n').collect();
    if !lines.iter().any(|l| under(l)) {
        return text.to_owned();
    }
    let mut out: Vec<String> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let next_is_path = lines.get(i + 1).is_some_and(|n| under(n));
        if l.trim() == "[附圖]" && next_is_path {
            continue;
        }
        if l.starts_with("[附件] 「") && next_is_path {
            continue;
        }
        if under(l) {
            if let Some(line) = file_line(root, Path::new(l.trim())) {
                out.push(line);
            }
            continue;
        }
        out.push((*l).to_owned());
    }
    out.join("\n")
}

/// What a sweep found under the attachments folder: every plain file (not hidden, no links)
/// with its size and age.
fn files_under(root: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut out = Vec::new();
    let mut todo = vec![(root.to_path_buf(), 0usize)];
    let mut seen = 0usize;
    while let Some((d, depth)) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            seen += 1;
            if seen > WALK_MAX {
                return out;
            }
            let name = e.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(m) = e.path().symlink_metadata() else {
                continue;
            };
            if m.file_type().is_dir() && depth < 3 {
                todo.push((e.path(), depth + 1));
            } else if m.file_type().is_file() {
                let at = m.modified().unwrap_or(std::time::UNIX_EPOCH);
                out.push((e.path(), m.len(), at));
            }
        }
    }
    out
}

/// Take away what is older than [`KEEP_SECS`], then the oldest until all is under `max`.
/// The number of files taken away.
pub fn sweep_at(root: &Path, now: std::time::SystemTime, keep: u64, max: u64) -> usize {
    let mut list = files_under(root);
    let mut gone = 0;
    let old = |at: std::time::SystemTime| now.duration_since(at).map_or(0, |d| d.as_secs()) > keep;
    list.retain(|(p, _, at)| {
        if old(*at) {
            if std::fs::remove_file(p).is_ok() {
                gone += 1;
            }
            return false;
        }
        true
    });
    list.sort_by_key(|(_, _, at)| *at);
    let mut total: u64 = list.iter().map(|(_, b, _)| *b).sum();
    for (p, b, _) in list {
        if total <= max {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            gone += 1;
            total = total.saturating_sub(b);
        }
    }
    gone
}

/// [`sweep_at`] the attachments folder, at most once every [`SWEEP_EVERY`] seconds.
pub fn sweep(now: i64, keep_days: Option<u64>) {
    use std::sync::atomic::{AtomicI64, Ordering};
    static LAST: AtomicI64 = AtomicI64::new(0);
    let last = LAST.load(Ordering::Relaxed);
    if now - last < SWEEP_EVERY {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    let Some(r) = root() else { return };
    if !r.is_dir() {
        return;
    }
    let gone = sweep_at(
        &r,
        std::time::SystemTime::now(),
        keep_secs(keep_days),
        TOTAL_MAX,
    );
    if gone > 0 {
        tracing::info!(gone, "duet attachments: old ones taken away");
    }
}

/// How long attachments are kept: the plugin page's 保留天數 (1 to 30) when it is set, else
/// [`KEEP_SECS`].
pub fn keep_secs(keep_days: Option<u64>) -> u64 {
    keep_days
        .filter(|d| (1..=30).contains(d))
        .map_or(KEEP_SECS, |d| d * 24 * 3600)
}

/// A post's `bot_files`: 1 to 12 `{file, name}` ([`crate::attach_file::parse_media`]'s files,
/// no picture ids); `None` when absent.
#[allow(clippy::result_unit_err)]
pub fn files_field(
    v: Option<&serde_json::Value>,
) -> Result<Option<Vec<crate::attach_file::Handed>>, ()> {
    let Some(v) = v else { return Ok(None) };
    if !v
        .as_array()
        .is_some_and(|a| a.iter().all(serde_json::Value::is_object))
    {
        return Err(());
    }
    match crate::attach_file::parse_media(Some(v)) {
        Ok(Some((ids, files))) if ids.is_empty() => Ok(Some(files)),
        _ => Err(()),
    }
}

/// Move `files` into the one bot seat the post calls and put their lines under its words
/// (the mailbox's letter names them by [`letter_files`]). A post that calls no seat, more than
/// one, or a seat that is not a bot is refused: a file is moved once.
pub async fn hand_files(
    st: &crate::api::AppState,
    deliveries: &mut [aib_store::MessageRow],
    files: &[crate::attach_file::Handed],
    text: &str,
) -> Result<(), Box<axum::response::Response>> {
    use axum::response::IntoResponse;
    let refuse = |code: &str, msg: &str| -> Box<axum::response::Response> {
        Box::new(
            (
                axum::http::StatusCode::BAD_REQUEST,
                axum::Json(serde_json::json!({"error": {"code": code, "message": msg}})),
            )
                .into_response(),
        )
    };
    let pending: Vec<usize> = deliveries
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.item.get("delivery").and_then(serde_json::Value::as_str) == Some("pending")
        })
        .map(|(i, _)| i)
        .collect();
    let [i] = pending[..] else {
        return Err(refuse(
            "bot_files_one_seat",
            "files go to one bot seat at a time",
        ));
    };
    let seat = deliveries[i].to_key.trim_start_matches("seat:").to_owned();
    let (store, id) = (st.store.clone(), seat.clone());
    let bot = tokio::task::spawn_blocking(move || store.seat_meta(&id))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .is_some_and(|m| crate::bot::is_bot(&m.provider));
    if !bot {
        return Err(refuse("seat_takes_no_files", "bot_files go to a bot seat"));
    }
    let moved = crate::attach_file::attach_to(st, &seat, files)
        .await
        .map_err(|c| Box::new(crate::attach_file::attach_refused(c)))?;
    let d = &mut deliveries[i];
    let mut w = d.body.clone().unwrap_or_else(|| text.to_owned());
    w.push('\n');
    w.push_str(&crate::attach_file::lines(&moved));
    d.body_sha256 = crate::threads::digest(&w);
    d.len = i64::try_from(w.len()).unwrap_or(i64::MAX);
    d.body = Some(w);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_keep_days_set_how_long_attachments_stay() {
        assert_eq!(keep_secs(None), KEEP_SECS);
        assert_eq!(keep_secs(Some(3)), 3 * 24 * 3600);
        assert_eq!(keep_secs(Some(0)), KEEP_SECS);
        assert_eq!(keep_secs(Some(99)), KEEP_SECS);
    }

    #[test]
    fn a_letter_names_each_attachment_without_this_computers_path() {
        let d = tempfile::tempdir().unwrap();
        let lib = d.path().join("Ez2").join("Vault");
        let root = root_beside(&lib).unwrap();
        assert_eq!(root, d.path().join("Ez2").join(ATTACH_NAME));
        let seat = folder_under(&root, "seat_bot1").unwrap();
        assert!(
            folder_under(&root, "../x").is_none(),
            "reason: seat_id_path"
        );
        let pic = seat.join("附圖").join("a.png");
        let vid = seat.join("附件").join("clip.mp4");
        for p in [&pic, &vid] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        }
        std::fs::write(&pic, b"\x89PNG\r\n\x1a\nrest").unwrap();
        std::fs::write(&vid, b"\0\0\0\x18ftypmp42rest-of-video").unwrap();
        let text = format!(
            "看這兩個\n\n[附圖]\n{}\n[附件] 「clip.mp4」(檔名是檔案自己帶的字)· 影片 MP4 · 25 B · sha 0123\n{}\n/elsewhere/not-ours.txt",
            pic.display(),
            vid.display()
        );
        let got = letter_files(&text, &root);
        let home = d.path().display().to_string();
        assert!(!got.contains(&home), "reason: local_path_shown {got}");
        assert!(got.starts_with("看這兩個\n"), "{got}");
        assert!(
            got.contains("[附件] Bot 附件/seat_bot1/附圖/a.png · 12 B · sha ")
                && got.contains(" · image/png"),
            "{got}"
        );
        assert!(
            got.contains("[附件] Bot 附件/seat_bot1/附件/clip.mp4 · 25 B · sha ")
                && got.contains(" · video/mp4"),
            "{got}"
        );
        assert!(
            !got.contains("[附圖]") && !got.contains("「clip.mp4」"),
            "{got}"
        );
        assert!(
            got.ends_with("/elsewhere/not-ours.txt"),
            "reason: other_line_lost"
        );
        // the sha is the file's own, 8 hex
        let line = got.lines().find(|l| l.contains("a.png")).unwrap();
        let sha = line
            .split("sha ")
            .nth(1)
            .unwrap()
            .split(' ')
            .next()
            .unwrap();
        use sha2::{Digest, Sha256};
        let want: String = Sha256::digest(b"\x89PNG\r\n\x1a\nrest")
            .iter()
            .take(4)
            .map(|x| format!("{x:02x}"))
            .collect();
        assert_eq!(sha, want);
        // no attachment: the words as they are
        assert_eq!(letter_files("只有字", &root), "只有字");
    }

    #[test]
    fn old_attachments_go_and_the_oldest_go_past_the_cap() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join(ATTACH_NAME);
        let seat = folder_under(&root, "seat_bot1").unwrap();
        let now = std::time::SystemTime::now();
        let put = |n: &str, b: usize, ago: u64| {
            let p = seat.join(n);
            std::fs::write(&p, vec![1u8; b]).unwrap();
            let f = std::fs::File::options().write(true).open(&p).unwrap();
            f.set_modified(now - std::time::Duration::from_secs(ago))
                .unwrap();
            p
        };
        let stale = put("stale.bin", 10, KEEP_SECS + 60);
        let older = put("older.bin", 60, 3600);
        let newer = put("newer.bin", 60, 60);
        std::fs::write(seat.join(".gitignore"), "*").unwrap();
        let gone = sweep_at(&root, now, KEEP_SECS, 100);
        assert_eq!(gone, 2);
        assert!(!stale.exists(), "reason: stale_kept");
        assert!(!older.exists(), "reason: oldest_kept_past_cap");
        assert!(newer.exists() && seat.join(".gitignore").exists());
    }
}
