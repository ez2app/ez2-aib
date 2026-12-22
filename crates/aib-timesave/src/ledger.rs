//! One file per round, one row per change, only ever added to
//! (`<AIB home>/state/aib-timesave/<project>/rounds/<round>.jsonl`; r3 §7).
//!
//! It saves time and tells people what happened. **It is no evidence** (DEV-RULES R24, R40): any
//! program of the same user can write it.
//!
//! A row cut short by a crash is closed off before the next one is written, so it cannot swallow
//! it. Rows that do not read, and rows from the future, are counted and said, never used.

use crate::item::State;
use crate::tree::{hash_parts, Mark};
use crate::wrong::Spot;
use aib_ledger::envelope::{parse_rfc3339_ms, rfc3339_ms};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The longest row.
const ROW_MAX: usize = 256 * 1024;
/// Items in one `list` row, and how much of a name is in it.
const LIST_ROW: usize = 200;
const LABEL_MAX: usize = 200;
/// How many rounds are kept, and looked through for an item's last run.
const KEEP: usize = 50;
/// A clock may be this far ahead of the one that wrote a row.
const AHEAD_MS: i64 = 5 * 60 * 1000;
/// A round is gone on with for this long (DEV-RULES R41).
pub const GO_ON_MS: i64 = 14 * 24 * 3600 * 1000;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// What a round is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub release: bool,
    /// None = not known.
    pub tree: Option<String>,
    pub env: Option<String>,
    /// `tree` is a commit's, not the folder's.
    pub of_commit: bool,
    /// The hash of every item's id, in the order listed, and how many there are.
    pub items: String,
    pub count: usize,
}

impl Head {
    pub fn items_of(ids: impl IntoIterator<Item = String>) -> (String, usize) {
        let ids: Vec<String> = ids.into_iter().collect();
        (hash_parts(ids.iter().map(String::as_bytes)), ids.len())
    }
}

/// One round being written. The project's lock is held as long as this lives.
pub struct Ledger {
    file: PathBuf,
    pub round: String,
    seq: usize,
    _lock: Lock,
}

/// How an item ended in a round that was read back.
#[derive(Debug, Clone, PartialEq)]
pub struct Past {
    pub state: State,
    pub why: Option<String>,
    pub secs: Option<f64>,
    pub at_ms: i64,
    /// `<round>:<row>`.
    pub row: String,
    pub tree: Option<String>,
    pub env: Option<String>,
    pub label: String,
    pub failed: Vec<String>,
    /// What went wrong in its own words, two lines at most.
    pub last_lines: Vec<String>,
    pub spots: Vec<Spot>,
    /// What was built, as it lay right after this one ran.
    pub built: Option<String>,
    /// Nothing had changed since its run before.
    pub again: bool,
}

/// What the kept rounds say.
#[derive(Debug, Default)]
pub struct History {
    pub last: BTreeMap<String, Past>,
    /// The newest round, whether or not it came to its end.
    pub newest: Option<Round>,
    /// Rows that were not read or are from the future.
    pub bad_rows: usize,
    /// How long each item took when it ran to its end, newest first, and whether nothing had
    /// changed since its run before.
    pub took: BTreeMap<String, Vec<(f64, bool)>>,
}

/// `<milliseconds, 15 digits>-<process>.jsonl`; anything else in the folder is not ours.
fn round_ms(p: &Path) -> Option<i64> {
    let (ms, pid) = p
        .file_name()?
        .to_str()?
        .strip_suffix(".jsonl")?
        .split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits(ms) && ms.len() == 15 && digits(pid))
        .then(|| ms.parse().ok())
        .flatten()
}

fn rounds(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("rounds"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| round_ms(p).is_some())
        .collect();
    v.sort();
    v
}

/// One round read back.
#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    pub name: String,
    pub head: Head,
    pub at_ms: i64,
    /// It came to its end.
    pub closed: bool,
    /// Every item listed, `(id, label)`.
    pub listed: Vec<(String, String)>,
    pub items: BTreeMap<String, Past>,
    /// How the project looked before the first item and after each batch; None = not known.
    pub marks: Vec<Option<Mark>>,
    /// Rows that do not read, besides one a crash cut short at the end.
    pub holes: usize,
    bad: usize,
}

impl Round {
    /// The project's own files were not the same from its first look to its last.
    pub fn moved(&self) -> bool {
        self.marks.windows(2).any(|m| match (&m[0], &m[1]) {
            (Some(a), Some(b)) => a.source != b.source,
            _ => true,
        })
    }
}

fn text(o: &Map<String, Value>, k: &str) -> Option<String> {
    o.get(k).and_then(Value::as_str).map(str::to_owned)
}

fn list<'a>(o: &'a Map<String, Value>, k: &str) -> impl Iterator<Item = &'a Value> {
    o.get(k).and_then(Value::as_array).into_iter().flatten()
}

fn spot(v: &Value) -> Option<Spot> {
    Some(Spot {
        file: v.get(0)?.as_str()?.to_owned(),
        line: u32::try_from(v.get(1)?.as_u64()?).ok()?,
    })
}

fn read_round(p: &Path, now: i64) -> Option<Round> {
    let name = p.file_stem()?.to_str()?.to_owned();
    let bytes = std::fs::read(p).ok()?;
    let mut head: Option<(Head, i64)> = None;
    let mut w = Round {
        name,
        head: Head {
            release: false,
            tree: None,
            env: None,
            of_commit: false,
            items: String::new(),
            count: 0,
        },
        at_ms: 0,
        closed: false,
        listed: Vec::new(),
        items: BTreeMap::new(),
        marks: Vec::new(),
        holes: 0,
        bad: 0,
    };
    let mut cut = false;
    // those that ended since the last look at the project
    let mut ended: Vec<String> = Vec::new();
    for (n, line) in bytes.split(|b| *b == b'\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        let row = std::str::from_utf8(line)
            .ok()
            .and_then(|l| aib_plugin::strict_json(l).ok());
        let at = |o: &Map<String, Value>| {
            text(o, "at")
                .and_then(|t| parse_rfc3339_ms(&t))
                .filter(|t| *t <= now + AHEAD_MS)
        };
        let took = row.as_ref().and_then(Value::as_object).and_then(|o| {
            let at = at(o)?;
            let ev = o.get("ev").and_then(Value::as_str)?;
            // the row before this one was cut short, and closed off when the round was gone on with
            if std::mem::take(&mut cut) && ev != "mended" {
                w.holes += 1;
            }
            match ev {
                "open" => {
                    let h = Head {
                        release: o.get("level").and_then(Value::as_str) != Some("dev"),
                        tree: text(o, "tree"),
                        env: text(o, "env"),
                        of_commit: o.get("of").and_then(Value::as_str) == Some("commit"),
                        items: text(o, "items")?,
                        count: usize::try_from(o.get("count")?.as_u64()?).ok()?,
                    };
                    head = Some((h, at));
                }
                "list" => {
                    let all: Option<Vec<_>> = list(o, "items")
                        .map(|i| {
                            let word = |k| i.get(k).and_then(Value::as_str).map(str::to_owned);
                            word(0).zip(word(1))
                        })
                        .collect();
                    w.listed.extend(all?);
                }
                "mark" => {
                    let whole = o.get("whole").and_then(Value::as_bool) == Some(true);
                    let m = text(o, "source")
                        .zip(text(o, "built"))
                        .map(|(source, built)| Mark {
                            source,
                            built,
                            whole,
                        });
                    for id in ended.drain(..) {
                        if let Some(p) = w.items.get_mut(&id) {
                            p.built = m.as_ref().map(|m| m.built.clone());
                        }
                    }
                    w.marks.push(m);
                }
                "state" => {
                    let (head, _) = head.as_ref()?;
                    let words = |k| {
                        let l = list(o, k).filter_map(|f| f.as_str().map(str::to_owned));
                        l.collect::<Vec<String>>()
                    };
                    let past = Past {
                        state: State::of(o.get("state").and_then(Value::as_str)?)?,
                        why: text(o, "why"),
                        secs: o.get("seconds").and_then(Value::as_f64),
                        at_ms: at,
                        row: format!("{}:{}", w.name, n + 1),
                        tree: head.tree.clone(),
                        env: head.env.clone(),
                        label: text(o, "label").unwrap_or_default(),
                        failed: words("failed"),
                        last_lines: words("last_lines"),
                        spots: list(o, "at_line").filter_map(spot).collect(),
                        built: None,
                        again: o.get("again").and_then(Value::as_bool) == Some(true),
                    };
                    let id = text(o, "id")?;
                    ended.push(id.clone());
                    w.items.insert(id, past);
                }
                "close" => w.closed = true,
                "go-on" => w.closed = false,
                "asked" | "mended" | "saved" => {}
                _ => return None,
            }
            Some(())
        });
        if took.is_none() {
            w.bad += 1;
            w.holes += usize::from(std::mem::replace(&mut cut, true));
        }
    }
    (w.head, w.at_ms) = head?;
    // the project changed while it ran: which of the two an item ran on is not known
    let moved = w.moved();
    for past in w.items.values_mut() {
        if moved {
            past.tree = None;
            past.again = false;
        }
        // it was at it when the round broke off
        if matches!(past.state, State::Base | State::Run) {
            past.state = State::NoRun;
            past.why = Some("interrupted".into());
        }
    }
    w.items.retain(|_, past| past.state.ended());
    Some(w)
}

/// The kept rounds of the project whose folder is `dir`.
pub fn history(dir: &Path, now: i64) -> History {
    let mut h = History::default();
    for (n, p) in rounds(dir).iter().rev().take(KEEP).enumerate() {
        let Some(w) = read_round(p, now) else {
            h.bad_rows += 1;
            continue;
        };
        h.bad_rows += w.bad;
        for (id, past) in &w.items {
            h.last.entry(id.clone()).or_insert_with(|| past.clone());
            // one that did not run to its end says nothing of how long it takes
            let whole = !matches!(past.state, State::NoRun | State::Reused);
            let secs = past.secs.filter(|s| whole && s.is_finite() && *s >= 0.0);
            if let Some(s) = secs {
                h.took.entry(id.clone()).or_default().push((s, past.again));
            }
        }
        if n == 0 {
            h.newest = Some(w);
        }
    }
    h
}

/// Is a round of the project whose folder is `dir` running now?
pub fn running(dir: &Path) -> bool {
    let file = dir.join("round.lock");
    file.is_file() && aib_ledger::take_lock(&file, Duration::from_millis(1)).is_err()
}

/// The project's lock.
pub struct Lock {
    _held: std::fs::File,
}

/// Why there is no lock.
pub const BUSY: &str = "another round of this project is running";

/// One round at a time. Taken before the record is read: another round may end in between.
pub fn lock(dir: &Path) -> Result<Lock, String> {
    let rounds = dir.join("rounds");
    aib_ledger::ensure_dir(&rounds)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    aib_ledger::take_lock(&dir.join("round.lock"), Duration::from_millis(200))
        .map(|_held| Lock { _held })
        .map_err(|_| BUSY.to_owned())
}

impl Ledger {
    /// A new round.
    pub fn open(
        dir: &Path,
        held: Lock,
        head: &Head,
        items: &[(&str, &str)],
    ) -> Result<Ledger, String> {
        for old in rounds(dir).iter().rev().skip(KEEP - 1) {
            // a round of ours, no longer looked at, and its outputs
            let _ = std::fs::remove_file(old);
            if let Some(stem) = old.file_stem() {
                let _ = std::fs::remove_dir_all(dir.join("out").join(stem));
            }
        }
        // later than every round there is, also when the clock was put back
        let newest = rounds(dir).last().and_then(|p| round_ms(p));
        let ms = newest.map_or(0, |n| n + 1).max(now_ms());
        let round = format!("{ms:015}-{}", std::process::id());
        let mut l = Ledger {
            file: dir.join("rounds").join(format!("{round}.jsonl")),
            round,
            seq: 0,
            _lock: held,
        };
        l.row(
            "open",
            json!({
                "level": if head.release { "release" } else { "dev" },
                "tree": head.tree, "env": head.env, "items": head.items, "count": head.count,
                "of": if head.of_commit { "commit" } else { "folder" },
            }),
        )?;
        // in parts: a row has a longest length
        for part in items.chunks(LIST_ROW) {
            let part: Vec<(&str, String)> = part
                .iter()
                .map(|(id, label)| (*id, label.chars().take(LABEL_MAX).collect()))
                .collect();
            l.row("list", json!({"items": part}))?;
        }
        Ok(l)
    }

    /// The round `round` gone on with: a row cut short is closed off first.
    pub fn go_on(dir: &Path, held: Lock, round: &str) -> Result<Ledger, String> {
        let file = dir.join("rounds").join(format!("{round}.jsonl"));
        let e = |e: std::io::Error| format!("{}: {e}", file.display());
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .append(true)
            .open(&file)
            .map_err(e)?;
        let len = f.metadata().map_err(e)?.len();
        let mut last = *b"\n";
        if len > 0 {
            f.seek(SeekFrom::Start(len - 1)).map_err(e)?;
            f.read_exact(&mut last).map_err(e)?;
        }
        let cut = last != *b"\n";
        if cut {
            f.write_all(b"\n").map_err(e)?;
            f.sync_all().map_err(e)?;
        }
        drop(f);
        let seq = std::fs::read(&file)
            .map_err(e)?
            .iter()
            .filter(|b| **b == b'\n')
            .count();
        let mut l = Ledger {
            file,
            round: round.to_owned(),
            seq,
            _lock: held,
        };
        if cut {
            l.row("mended", json!({}))?;
        }
        l.row("go-on", json!({}))?;
        Ok(l)
    }

    pub fn mark(&mut self, m: Option<&Mark>) -> Result<(), String> {
        let o = m.map_or(
            json!({}),
            |m| json!({"source": m.source, "built": m.built, "whole": m.whole}),
        );
        self.row("mark", o).map(|_| ())
    }

    /// One row, on the disk when this returns; its number.
    pub fn row(&mut self, ev: &str, mut o: Value) -> Result<String, String> {
        o["v"] = json!(1);
        o["ev"] = json!(ev);
        o["at"] = json!(rfc3339_ms(now_ms()));
        aib_ledger::append(&self.file, &o.to_string(), ROW_MAX)
            .map_err(|e| format!("the ledger: {e:?}"))?;
        self.seq += 1;
        Ok(format!("{}:{}", self.round, self.seq))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(tree: Option<&str>) -> Head {
        Head {
            release: false,
            tree: tree.map(Into::into),
            env: Some("e".into()),
            of_commit: false,
            items: "ab".into(),
            count: 2,
        }
    }
    const AB: &[(&str, &str)] = &[("a", "A"), ("b", "B")];
    fn put(l: &mut Ledger, id: &str, state: &str) -> String {
        l.row("state", json!({"id": id, "state": state})).unwrap()
    }

    #[test]
    fn a_round_broken_off_says_which_item_it_was_at_and_the_others_stand() {
        let d = tempfile::tempdir().unwrap();
        let mut l = Ledger::open(d.path(), lock(d.path()).unwrap(), &head(Some("t")), AB).unwrap();
        let row = put(&mut l, "a", "bit");
        put(&mut l, "b", "wait");
        put(&mut l, "b", "run");
        let (file, round) = (l.file.clone(), l.round.clone());
        drop(l);
        // cut short in the middle of the next row
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        f.write_all(br#"{"v":1,"ev":"state","id":"b","sta"#)
            .unwrap();
        drop(f);
        let h = history(d.path(), now_ms());
        assert_eq!(h.last["a"].state, State::Bit);
        assert_eq!(h.last["a"].row, row, "reason: row_number_off");
        assert_eq!(h.last["a"].tree.as_deref(), Some("t"));
        assert_eq!(h.last["b"].state, State::NoRun);
        assert_eq!(h.last["b"].why.as_deref(), Some("interrupted"));
        assert_eq!(h.bad_rows, 1);
        let r = h.newest.unwrap();
        assert_eq!(
            (r.name.as_str(), r.closed, r.holes),
            (round.as_str(), false, 0)
        );
        assert_eq!(r.listed[1], ("b".to_owned(), "B".to_owned()));
        // gone on with: the next row is whole, not glued to the half one
        let mut l = Ledger::go_on(d.path(), lock(d.path()).unwrap(), &round).unwrap();
        let row = put(&mut l, "b", "bit");
        l.row("close", json!({})).unwrap();
        drop(l);
        let h = history(d.path(), now_ms());
        assert_eq!(h.last["b"].state, State::Bit, "reason: row_swallowed");
        assert_eq!(h.last["b"].row, row, "reason: row_number_off");
        let r = h.newest.unwrap();
        assert_eq!((r.closed, r.holes), (true, 0));
    }

    #[test]
    fn a_row_from_the_future_or_that_does_not_read_is_counted_not_used() {
        let d = tempfile::tempdir().unwrap();
        let mut l = Ledger::open(d.path(), lock(d.path()).unwrap(), &head(Some("t")), AB).unwrap();
        put(&mut l, "a", "miss");
        let file = l.file.clone();
        drop(l);
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        for row in [
            r#"{"v":1,"ev":"state","at":"2099-01-01T00:00:00.000Z","id":"a","state":"bit"}"#,
            r#"{"v":1,"ev":"state","id":"a","state":"bit"}"#,
            r#"{"v":1,"ev":"state","at":"2026-01-01T00:00:00.000Z","id":"a","state":"fine"}"#,
            r#"{"v":1,"ev":"state","at":"2026-01-01T00:00:00.000Z","id":"a","state":"miss","state":"bit"}"#,
        ] {
            writeln!(f, "{row}").unwrap();
        }
        drop(f);
        let h = history(d.path(), now_ms());
        assert_eq!(h.last["a"].state, State::Miss, "reason: bad_row_used");
        assert_eq!(h.bad_rows, 4);
        assert!(h.newest.unwrap().holes > 0, "reason: hole_not_said");
    }

    #[test]
    fn two_rounds_of_one_project_do_not_run_at_once_and_the_newest_counts() {
        let d = tempfile::tempdir().unwrap();
        let mut l = Ledger::open(d.path(), lock(d.path()).unwrap(), &head(None), AB).unwrap();
        assert!(lock(d.path()).is_err());
        put(&mut l, "a", "miss");
        l.row("close", json!({})).unwrap();
        // the next one is later, also within the same millisecond
        drop(l);
        let mut l = Ledger::open(d.path(), lock(d.path()).unwrap(), &head(None), AB).unwrap();
        put(&mut l, "a", "bit");
        l.row("close", json!({})).unwrap();
        drop(l);
        assert_eq!(history(d.path(), now_ms()).last["a"].state, State::Bit);
    }

    /// How long a check takes: only runs that came to an end, newest first, and "nothing had
    /// changed" only where that held all through the round.
    #[test]
    fn how_long_it_took_is_kept_newest_first_and_only_of_whole_runs() {
        let d = tempfile::tempdir().unwrap();
        let mark = |s: &str| Mark {
            source: s.into(),
            built: "b".into(),
            whole: true,
        };
        let rounds = [
            ("bit", json!(1.0), true, "s"),
            ("miss", json!(2.0), false, "s"),
            ("norun", json!(3.0), true, "s"),
            ("bit", json!(-4.0), true, "s"),
            // the files moved while it ran
            ("bit", json!(5.0), true, "other"),
            ("unsure", json!(6.0), true, "s"),
        ];
        for (state, secs, again, after) in rounds {
            let mut l =
                Ledger::open(d.path(), lock(d.path()).unwrap(), &head(Some("t")), AB).unwrap();
            l.mark(Some(&mark("s"))).unwrap();
            let row = json!({"id": "a", "state": state, "seconds": secs, "again": again});
            l.row("state", row).unwrap();
            l.mark(Some(&mark(after))).unwrap();
            l.row("close", json!({})).unwrap();
        }
        let took = history(d.path(), now_ms()).took;
        assert_eq!(
            took["a"],
            [(6.0, true), (5.0, false), (2.0, false), (1.0, true)]
        );
    }

    /// Many items fit, a name in the folder that is not a round's is left alone, and a round that
    /// runs is known to run.
    #[test]
    fn a_long_list_is_kept_whole_and_a_strange_file_is_no_round() {
        let d = tempfile::tempdir().unwrap();
        let ids: Vec<String> = (0..5_000).map(|n| format!("{n:064}")).collect();
        let long = "名".repeat(500);
        let items: Vec<(&str, &str)> = ids.iter().map(|i| (i.as_str(), long.as_str())).collect();
        assert!(!running(d.path()));
        let l = Ledger::open(d.path(), lock(d.path()).unwrap(), &head(None), &items).unwrap();
        assert!(running(d.path()), "reason: running_not_seen");
        drop(l);
        // another test may start a program just then, which holds what is open for a moment
        let free =
            aib_ledger::take_lock(&d.path().join("round.lock"), Duration::from_secs(5)).is_ok();
        assert!(free, "reason: still_held");
        // the second is how a ledger by the month is called
        let strange = ["my-notes.jsonl", "2026-12.jsonl"].map(|n| d.path().join("rounds").join(n));
        for s in &strange {
            std::fs::write(s, "mine").unwrap();
        }
        let h = history(d.path(), now_ms());
        assert_eq!(h.bad_rows, 0, "reason: strange_file_read");
        let r = h.newest.unwrap();
        assert_eq!(r.listed.len(), 5_000, "reason: list_cut");
        for _ in 0..KEEP {
            Ledger::open(d.path(), lock(d.path()).unwrap(), &head(None), AB).unwrap();
        }
        for s in &strange {
            assert!(s.is_file(), "reason: strange_file_deleted");
        }
        assert_eq!(rounds(d.path()).len(), KEEP);
    }
}
