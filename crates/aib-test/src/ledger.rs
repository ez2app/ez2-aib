//! The record: one JSON line when an item starts, one when it ends, through `aib-ledger`.
//!
//! What is lost never makes a test look better than it is:
//! - an end that is missing (the program was stopped) leaves a start: `interrupted`;
//! - a line cut short is closed off and marked with a `cut` line before the next one is
//!   written, so it cannot swallow it; the start before it still tells whose it was;
//! - any other line that cannot be read, or one with a time in the future, may have been a
//!   red of any item: nothing before it counts.

use crate::item::{Item, Runner};
use crate::print::sum_of;
use crate::run::{Level, State};
use aib_ledger::envelope::{parse_rfc3339_ms, rfc3339_ms};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOCK_WAIT: Duration = Duration::from_secs(10);
/// One item's line; a test that reads more than fits is kept as one that cannot be told.
pub const MAX_LINE: usize = 4 * 1024 * 1024;
/// Over this the file is written anew with only what still counts.
const COMPACT_AT: u64 = 32 * 1024 * 1024;
/// Ended lines kept for each item then.
const KEEP: usize = 8;
/// A clock may be this far ahead of the one that wrote the line.
const AHEAD_MS: i64 = 2 * 60 * 1000;

/// How many cases a test file ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cells {
    pub ran: u32,
    pub failed: u32,
    pub skipped: u32,
}

/// One case that did not pass. What the tool did not say is absent, never guessed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fail {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Everything a test asked of the machine, as far as it could be seen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    /// Read: the sum of the bytes.
    pub files: BTreeMap<String, Option<String>>,
    /// Listed: the sum of the names.
    pub dirs: BTreeMap<String, String>,
    /// Asked whether it is there: `file`, `dir` or `none`.
    pub asked: BTreeMap<String, String>,
    /// Looked for as a module: folder, name, the sum of the names that begin so.
    pub stems: Vec<(String, String, String)>,
}

impl Seen {
    pub fn count(&self) -> usize {
        self.files.len()
    }
}

/// One line. `run` before an item starts, `row` when it ended, `cut` after a half line.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub v: u32,
    pub kind: String,
    /// `YYYY-MM-DDTHH:MM:SS.mmmZ`, written by this crate.
    pub at: String,
    /// The same on the `run` and the `row` of one go.
    pub go: String,
    pub id: String,
    pub file: String,
    pub runner: String,
    pub level: String,
    pub state: String,
    pub why: String,
    pub secs: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cells: Option<Cells>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fails: Vec<Fail>,
    /// Why this run cannot stand for a later one; empty = everything was seen.
    pub cannot: Vec<String>,
    pub seen: Seen,
    /// The names of the settings and a salted sum of each value.
    pub env: BTreeMap<String, String>,
    pub tool: BTreeMap<String, String>,
    /// Used again: the `go` it stands on.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub of: String,
}

impl Row {
    pub fn at_ms(&self) -> i64 {
        parse_rfc3339_ms(&self.at).unwrap_or(i64::MAX)
    }

    pub fn passed(&self) -> bool {
        self.state == State::Bit.code()
    }

    /// Everything the result stands on; two runs with the same key must give the same answer.
    pub fn key(&self) -> String {
        let part = |v: Result<Vec<u8>, _>| v.unwrap_or_default();
        sum_of(&[
            self.id.as_bytes(),
            &part(serde_json::to_vec(&self.tool)),
            &part(serde_json::to_vec(&self.env)),
            &part(serde_json::to_vec(&self.seen)),
        ])
    }
}

/// What the record says about one item, oldest first; only runs that really ended.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct History {
    pub rows: Vec<Row>,
    /// The last start has no end.
    pub interrupted: bool,
    /// Something in the record cannot be read, and it may have been about this item.
    pub damaged: bool,
}

/// One project's lines at one level, read once and kept in step with what is appended.
#[derive(Debug)]
pub struct Ledger {
    path: PathBuf,
    by: BTreeMap<(String, String), History>,
}

fn key_of(runner: &str, file: &str) -> (String, String) {
    (runner.to_owned(), file.to_owned())
}

impl Ledger {
    pub fn open(dir: &Path, level: Level, now_ms: i64) -> Result<Self, String> {
        private_dir(dir)?;
        let path = dir.join(match level {
            Level::Dev => "dev.jsonl",
            Level::Release => "release.jsonl",
        });
        let mut l = Self {
            path,
            by: BTreeMap::new(),
        };
        let held = aib_ledger::take_lock(&l.lock_path(), LOCK_WAIT)?;
        let text = match aib_ledger::read(&l.path).map_err(|e| format!("read: {e}"))? {
            aib_ledger::Read::Missing => return Ok(l),
            aib_ledger::Read::Text(t) => t,
            aib_ledger::Read::NotUtf8 => {
                // no line of it can be told from another: put aside, begin again
                let aside = l.path.with_extension(format!("{now_ms}.unreadable"));
                std::fs::rename(&l.path, &aside).map_err(|e| format!("put aside: {e}"))?;
                return Ok(l);
            }
        };
        l.by = read_text(&text, now_ms);
        if !text.is_empty() && !text.ends_with('\n') {
            l.close_half()?;
        }
        if text.len() as u64 > COMPACT_AT {
            l.compact()?;
        }
        drop(held);
        Ok(l)
    }

    fn lock_path(&self) -> PathBuf {
        self.path.with_extension("lock")
    }

    fn close_half(&self) -> Result<(), String> {
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&self.path)
            .map_err(|e| format!("open: {e}"))?;
        f.write_all(b"\n{\"v\":1,\"kind\":\"cut\"}\n")
            .and_then(|()| f.sync_all())
            .map_err(|e| format!("write: {e}"))
    }

    pub fn history(&self, item: &Item) -> History {
        self.by
            .get(&key_of(item.runner.word(), &item.file))
            .cloned()
            .unwrap_or_default()
    }

    /// Append one line. A `row` over [`MAX_LINE`] is kept without what was read.
    pub fn append(&mut self, mut row: Row) -> Result<(), String> {
        row.v = 1;
        let mut line = serde_json::to_string(&row).map_err(|e| e.to_string())?;
        if line.len() >= MAX_LINE {
            row.seen = Seen::default();
            row.fails.truncate(20);
            row.cannot.push("reads-too-much".into());
            line = serde_json::to_string(&row).map_err(|e| e.to_string())?;
        }
        let held = aib_ledger::take_lock(&self.lock_path(), LOCK_WAIT)?;
        if half_line(&self.path)? {
            self.close_half()?; // another program was stopped while it wrote
        }
        aib_ledger::append(&self.path, &line, MAX_LINE).map_err(|e| format!("{e:?}"))?;
        drop(held);
        take(&mut self.by, row);
        Ok(())
    }

    /// Only what still counts, written beside and moved over. The lock is held.
    fn compact(&self) -> Result<(), String> {
        let mut out = String::new();
        for h in self.by.values() {
            if h.damaged || h.interrupted {
                continue; // it is run next time either way
            }
            for (i, r) in h
                .rows
                .iter()
                .rev()
                .take(KEEP)
                .enumerate()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
            {
                debug_assert!(i < KEEP);
                out.push_str(&serde_json::to_string(r).map_err(|e| e.to_string())?);
                out.push('\n');
            }
        }
        let new = self.path.with_extension("new");
        std::fs::write(&new, out)
            .and_then(|()| std::fs::File::open(&new)?.sync_all())
            .and_then(|()| std::fs::rename(&new, &self.path))
            .map_err(|e| format!("compact: {e}"))
    }
}

fn half_line(p: &Path) -> Result<bool, String> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let mut f = match std::fs::File::open(p) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("open: {e}")),
    };
    if f.metadata().map_err(|e| format!("size: {e}"))?.len() == 0 {
        return Ok(false);
    }
    let mut last = [0_u8];
    f.seek(SeekFrom::End(-1))
        .and_then(|_| f.read_exact(&mut last))
        .map_err(|e| format!("read: {e}"))?;
    Ok(last != *b"\n")
}

/// Only the person's own account may look in.
fn private_dir(dir: &Path) -> Result<(), String> {
    aib_ledger::ensure_dir(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    Ok(())
}

type By = BTreeMap<(String, String), History>;

fn take(by: &mut By, row: Row) {
    let h = by.entry(key_of(&row.runner, &row.file)).or_default();
    if row.kind == "run" {
        h.interrupted = true;
        h.rows.push(row); // marks whose end is awaited; taken off again below
        return;
    }
    if row.state == State::Reused.code() {
        return; // stands on an earlier run, says nothing new
    }
    if let Some(at) = h
        .rows
        .iter()
        .position(|r| r.kind == "run" && r.go == row.go)
    {
        h.rows.remove(at);
    }
    h.interrupted = h.rows.iter().any(|r| r.kind == "run");
    h.damaged = false;
    h.rows.push(row);
}

fn read_text(text: &str, now_ms: i64) -> By {
    let mut by = By::new();
    let mut lines: Vec<&str> = text.split('\n').collect();
    // cut short: its start is still there without an end, which is what counts
    lines.pop();
    for (n, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let row = serde_json::from_str::<Row>(line)
            .ok()
            .filter(|r| r.v == 1 && matches!(r.kind.as_str(), "run" | "row" | "cut"));
        match row {
            Some(r) if r.kind == "cut" => {}
            Some(r) if parse_rfc3339_ms(&r.at).is_some_and(|t| t <= now_ms + AHEAD_MS) => {
                take(&mut by, r);
            }
            _ => {
                let half = lines
                    .get(n + 1)
                    .is_some_and(|l| l.contains("\"kind\":\"cut\""));
                if !half {
                    for h in by.values_mut() {
                        h.damaged = true;
                    }
                }
            }
        }
    }
    // a start whose end was cut: at most one matters, and an old one does not outlive a new end
    for h in by.values_mut() {
        h.interrupted = h.rows.last().is_some_and(|r| r.kind == "run");
        h.rows.retain(|r| r.kind == "row");
    }
    by
}

/// A line for an item that is about to run, or ended.
pub fn line(kind: &str, item: &Item, level: Level, go: &str, at_ms: i64) -> Row {
    Row {
        v: 1,
        kind: kind.into(),
        at: rfc3339_ms(at_ms),
        go: go.into(),
        id: item.id.clone(),
        file: item.file.clone(),
        runner: Runner::word(&item.runner).into(),
        level: level.word().into(),
        ..Row::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_800_000_000_000;

    fn item(file: &str) -> Item {
        Item {
            id: format!("id-{file}"),
            file: file.into(),
            runner: Runner::Node,
            always: false,
        }
    }

    fn end(file: &str, go: &str, state: State, at: i64) -> Row {
        let mut r = line("row", &item(file), Level::Dev, go, at);
        r.state = state.code().into();
        r
    }

    fn open(d: &Path) -> Ledger {
        Ledger::open(d, Level::Dev, T0 + 1000).unwrap()
    }

    #[test]
    fn a_start_without_an_end_is_an_interrupted_run() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        l.append(line("run", &item("a"), Level::Dev, "1", T0))
            .unwrap();
        l.append(end("a", "1", State::Bit, T0 + 1)).unwrap();
        assert!(!l.history(&item("a")).interrupted);
        l.append(line("run", &item("a"), Level::Dev, "2", T0 + 2))
            .unwrap();
        for h in [l.history(&item("a")), open(d.path()).history(&item("a"))] {
            assert!(h.interrupted);
        }
        assert_eq!(open(d.path()).history(&item("a")).rows.len(), 1);
    }

    #[test]
    fn half_a_line_costs_its_own_item_only() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        l.append(end("b", "0", State::Bit, T0)).unwrap();
        l.append(line("run", &item("a"), Level::Dev, "1", T0))
            .unwrap();
        let p = d.path().join("dev.jsonl");
        let mut text = std::fs::read_to_string(&p).unwrap();
        text.push_str(r#"{"v":1,"kind":"row","at":"20"#);
        std::fs::write(&p, &text).unwrap();
        let mut l = open(d.path());
        assert!(l.history(&item("a")).interrupted);
        assert!(!l.history(&item("b")).damaged);
        l.append(end("c", "3", State::Bit, T0)).unwrap();
        let l = open(d.path());
        assert_eq!(
            l.history(&item("c")).rows.len(),
            1,
            "not glued to the half line"
        );
        assert!(l.history(&item("a")).interrupted);
        assert!(!l.history(&item("b")).damaged);
    }

    #[test]
    fn a_line_that_cannot_be_read_may_have_been_anyones_red() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        l.append(end("a", "1", State::Bit, T0)).unwrap();
        let p = d.path().join("dev.jsonl");
        let mut text = std::fs::read_to_string(&p).unwrap();
        text.push_str("\u{0}\u{0}\n");
        std::fs::write(&p, &text).unwrap();
        let mut l = open(d.path());
        assert!(l.history(&item("a")).damaged);
        l.append(end("a", "2", State::Bit, T0)).unwrap();
        assert!(
            !open(d.path()).history(&item("a")).damaged,
            "a run after it counts"
        );
    }

    #[test]
    fn a_time_in_the_future_is_a_bad_line() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        l.append(end("a", "1", State::Bit, T0)).unwrap();
        l.append(end("a", "2", State::Miss, T0 + 86_400_000))
            .unwrap();
        let h = open(d.path()).history(&item("a"));
        assert!(h.damaged);
        assert_eq!(h.rows.len(), 1);
    }

    #[test]
    fn a_reused_line_never_hides_the_run_before_it() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        l.append(end("a", "1", State::Miss, T0)).unwrap();
        l.append(end("a", "2", State::Reused, T0)).unwrap();
        assert_eq!(l.history(&item("a")).rows.last().unwrap().go, "1");
        assert_eq!(
            open(d.path()).history(&item("a")).rows.last().unwrap().go,
            "1"
        );
    }

    #[test]
    fn written_anew_it_says_the_same() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        for n in 0..12 {
            l.append(end("a", &n.to_string(), State::Bit, T0 + n))
                .unwrap();
        }
        l.append(end("b", "x", State::Miss, T0)).unwrap();
        l.compact().unwrap();
        let l = open(d.path());
        assert_eq!(l.history(&item("a")).rows.len(), KEEP);
        assert_eq!(l.history(&item("a")).rows.last().unwrap().go, "11");
        assert!(!l.history(&item("b")).rows[0].passed());
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_is_the_persons_own() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = tempfile::tempdir().unwrap();
        let at = d.path().join("x");
        Ledger::open(&at, Level::Dev, T0).unwrap();
        assert_eq!(
            std::fs::metadata(&at).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}
