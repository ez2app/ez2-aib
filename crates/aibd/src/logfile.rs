//! `<data>/aibd.log` (ebab8 12-02 03:30): the server's log lines kept in its own data folder
//! beside stderr, so a desktop aibd's answers can be read without its window. The folder must
//! already be there (aibd never makes it for a log); a file past [`LIMIT`] at start is moved to
//! `aibd.log.1` (one kept), so it cannot grow without end.

use std::fs::{File, OpenOptions};
use std::path::Path;

/// The log file's name in the data folder.
pub const NAME: &str = "aibd.log";

/// A file this size or larger at start is moved aside first.
pub const LIMIT: u64 = 20 * 1024 * 1024;

/// The log file to append to, or `None` when the folder is not there or the file cannot be
/// opened (then the log stays on stderr only).
pub fn open(data: &Path) -> Option<File> {
    if !data.is_dir() {
        return None;
    }
    let path = data.join(NAME);
    if std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() >= LIMIT) {
        let _ = std::fs::rename(&path, data.join(format!("{NAME}.1")));
    }
    let mut o = OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path).ok()
}

/// `now` as the log's timestamp (UTC, RFC 3339, seconds).
pub fn now_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    crate::install::rfc3339(secs)
}

/// From now on a panic is also written to `<data>/aibd.log` (3e53b REVIEW-win-no-console-plan-r0
/// M2: an aibd started with no window has nowhere else to say it), then said as before. Its own
/// write ([`append_line`]), not through the log's lock, which the panicking thread may hold.
pub fn log_panics(data: std::path::PathBuf) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        append_line(&data, &panic_record(&info.to_string()));
        before(info);
    }));
}

/// The log line for a panic (`what` is the panic's own message and place).
pub fn panic_record(what: &str) -> String {
    serde_json::json!({
        "timestamp": now_stamp(),
        "level": "ERROR",
        "target": "aibd::panic",
        "fields": {"message": "aibd panicked", "panic": what},
    })
    .to_string()
}

/// Append one `line` to `<data>/aibd.log` on its own, for a writer that is not aibd's log
/// (the panic hook, `aib-start`): the folder must be there; the file is never moved aside here
/// (only aibd's own start does that), and a failure is silent (there is nowhere else to say it).
pub fn append_line(data: &Path, line: &str) {
    use std::io::Write;
    if !data.is_dir() {
        return;
    }
    let mut o = OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    if let Ok(mut f) = o.open(data.join(NAME)) {
        // one write of the whole line, so it is not split by another writer's
        let _ = f.write_all(format!("{}\n", line.trim_end_matches('\n')).as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_log_is_kept_in_the_data_folder_and_moved_aside_when_too_large() {
        let d = tempfile::tempdir().unwrap();
        assert!(
            open(&d.path().join("missing")).is_none(),
            "reason: no_folder_no_file"
        );
        assert!(
            !d.path().join("missing").exists(),
            "reason: folder_not_made"
        );
        let mut f = open(d.path()).expect("opened");
        writeln!(f, "one").unwrap();
        drop(f);
        let mut f = open(d.path()).expect("reopened");
        writeln!(f, "two").unwrap();
        drop(f);
        assert_eq!(
            std::fs::read_to_string(d.path().join(NAME)).unwrap(),
            "one\ntwo\n",
            "reason: appended"
        );
        std::fs::File::create(d.path().join(NAME))
            .unwrap()
            .set_len(LIMIT)
            .unwrap();
        let mut f = open(d.path()).expect("after limit");
        writeln!(f, "new").unwrap();
        drop(f);
        assert_eq!(
            std::fs::metadata(d.path().join(format!("{NAME}.1")))
                .unwrap()
                .len(),
            LIMIT,
            "reason: old_moved_aside"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join(NAME)).unwrap(),
            "new\n",
            "reason: fresh_file"
        );
    }
    #[test]
    fn a_line_from_another_writer_is_appended_and_never_moves_the_file() {
        let d = tempfile::tempdir().unwrap();
        append_line(&d.path().join("missing"), "x");
        assert!(
            !d.path().join("missing").exists(),
            "reason: folder_not_made"
        );
        std::fs::File::create(d.path().join(NAME))
            .unwrap()
            .set_len(LIMIT)
            .unwrap();
        append_line(d.path(), "one\n");
        append_line(d.path(), "two");
        assert!(
            !d.path().join(format!("{NAME}.1")).exists(),
            "reason: not_moved_aside"
        );
        let all = std::fs::read(d.path().join(NAME)).unwrap();
        assert!(all.ends_with(b"one\ntwo\n"), "reason: appended_one_each");
        assert!(now_stamp().ends_with('Z'), "reason: utc_stamp");
        let p: serde_json::Value = serde_json::from_str(&panic_record("boom\nat x.rs:1")).unwrap();
        assert_eq!(
            p["fields"]["panic"], "boom\nat x.rs:1",
            "reason: panic_kept"
        );
        assert!(!panic_record("a\nb").contains('\n'), "reason: one_line");
    }
}
