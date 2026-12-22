//! What a seat is told of the second brain it is bound to each time it starts: the newest notes,
//! put together by [`crate::brain_brief`] from the library as it is now, in front of the first
//! words anyone says to it ([`crate::sessions::Sessions::set_brief`]). No AI is asked and nothing
//! in the library is written. An open ([`crate::seats`] `open_checked`) and every later start
//! ([`crate::revive`] `rejoin_with`) both ask [`at_start`]; the seat starts whatever comes of it.
//!
//! - Two places are read: the brain's own folder and `AIB-notes/<YYYY-MM>/` in it. Links are not
//!   followed, a file the cloud has not put here is not fetched, and it is given up after
//!   [`WAIT`].
//! - The notes go to the company whose program the seat runs. Which one that may be is kept per
//!   seat ([`Kept::brands`]): a seat moved to another brand is not told, at that start or a later
//!   one, until a person says so.
//! - What was told is said to the person's page in numbers and a fixed word ([`Kept::said`]):
//!   never a note's words, its path or the brain's route.
//!
//! PENDING SECURITY REVIEW (DEV-RULES R17, R49), not final: notes go to a seat's program by
//! themselves, also to a seat that has no tool to read them. That they are data is only told to
//! it; it is no fence.

use crate::brain_brief::{brief, Ask, Brief, Item, Record};
use crate::merge_notes::Entry;
use crate::note_fmt_read::{read as read_note, Read, Shelf, FILE_MAX};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// How long reading a brain may take before the seat starts without it.
pub const WAIT: Duration = Duration::from_secs(2);
/// Files looked at by name. A brain with more is not told: which are its newest is not known.
pub const NAMES_MAX: usize = 20_000;
/// The newest of them are opened.
pub const OPEN_MAX: usize = 200;
/// How far ahead of the clock a name's time may be and still be believed.
const AHEAD_MS: i64 = 10 * 60 * 1000;

/// What aibd keeps of a seat's brief, one small file beside its persona's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// The brands whose program may be told.
    pub brands: Vec<String>,
    /// The brain last told, by uid and title: a conversation that goes on hears when it changed.
    #[serde(default)]
    pub brain: Option<(String, String)>,
    /// What the page is told of the last start.
    #[serde(default)]
    pub said: Value,
}

fn file(dir: &Path, seat_id: &str) -> Option<PathBuf> {
    crate::assign::seat_id_ok(seat_id).then(|| dir.join(format!("brief-of-{seat_id}.json")))
}

/// What is kept; `Ok(None)`: nothing yet. One that is there and cannot be read is an error: which
/// brand may be told is then not known.
fn kept(dir: &Path, seat_id: &str) -> Result<Option<Kept>, ()> {
    match std::fs::read(file(dir, seat_id).ok_or(())?) {
        Ok(b) => serde_json::from_slice(&b).map(Some).map_err(|_| ()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

fn keep(dir: &Path, seat_id: &str, k: &Kept) -> bool {
    let done = file(dir, seat_id)
        .zip(serde_json::to_vec(k).ok())
        .map(|(p, b)| crate::platform::write_private_file(&p, &b));
    matches!(done, Some(Ok(())))
}

/// Fill `brain_told` in each row of the person's list: what [`at_start`] answered last, null for
/// a seat that has not started since there is this, or has no brain. A seat's own list has no
/// such field.
pub fn fill(rows: &mut [Value], dir: &Path) {
    for v in rows {
        let said = v["seat_id"]
            .as_str()
            .filter(|_| !v["brain"].is_null())
            .and_then(|id| kept(dir, id).ok().flatten());
        v["brain_told"] = said.map(|k| k.said).unwrap_or_default();
    }
}

/// The seat that starts.
#[derive(Debug, Clone, Copy)]
pub struct Seat<'a> {
    pub id: &'a str,
    pub provider: &'a str,
    pub mode: &'a str,
    pub route: Option<&'a str>,
    /// It goes on in the conversation it had.
    pub goes_on: bool,
}

/// Put together what this seat is told of its brain, for the first words it gets once it runs,
/// and answer what the page says of it: `null` for a seat with no brain.
pub async fn at_start(st: &crate::api::AppState, seat: Seat<'_>) -> Value {
    st.sessions.forget_brief(seat.id);
    let Some(route) = seat.route.filter(|r| !r.is_empty()) else {
        return Value::Null;
    };
    let dir = st.sessions.private_dir().to_path_buf();
    let (d, id) = (dir.clone(), seat.id.to_owned());
    let before = tokio::task::spawn_blocking(move || kept(&d, &id))
        .await
        .unwrap_or(Err(()));
    let mut k = match may_be_told(before, seat.provider) {
        Ok(k) => k,
        // its record is left as it is: only what the page reads changes
        Err((k, why)) => {
            let said = nothing(why);
            if let Some(k) = k {
                let k = Kept {
                    said: said.clone(),
                    ..k
                };
                write(dir, seat.id, k).await;
            }
            return said;
        }
    };
    let got = if crate::catch_up::told_nothing(Some(seat.mode)) {
        Err("mode_not_told")
    } else {
        let last = k.brain.as_ref().filter(|_| seat.goes_on);
        within_time(st, route.to_owned(), last.cloned()).await
    };
    let mut text = None;
    match got {
        Ok(t) => {
            k.said = said_of(&t);
            k.brain = Some(t.brain);
            text = t.brief.text;
        }
        Err(why) => k.said = nothing(why),
    }
    // told only once it is kept to whom: else a later start would not know
    let said = k.said.clone();
    if !write(dir, seat.id, k).await {
        return nothing("not_kept");
    }
    if let Some(t) = text {
        st.sessions.set_brief(seat.id, t);
    }
    said
}

async fn write(dir: PathBuf, seat_id: &str, k: Kept) -> bool {
    let id = seat_id.to_owned();
    let done = tokio::task::spawn_blocking(move || keep(&dir, &id, &k)).await;
    if !matches!(done, Ok(true)) {
        tracing::warn!(seat = %seat_id, "what the seat was told of its brain was not kept");
    }
    matches!(done, Ok(true))
}

/// The record to go on with when `brand` may be told, else why not. A seat with none yet (it opens
/// now, or was opened before there was this) may be told in the brand it has.
fn may_be_told(
    before: Result<Option<Kept>, ()>,
    brand: &str,
) -> Result<Kept, (Option<Kept>, &'static str)> {
    match before {
        Err(()) => Err((None, "record_unreadable")),
        Ok(None) => Ok(Kept {
            brands: vec![brand.to_owned()],
            ..Kept::default()
        }),
        Ok(Some(k)) if k.brands.iter().any(|b| b == brand) => Ok(k),
        Ok(Some(k)) => Err((Some(k), "other_brand")),
    }
}

/// Nothing was told, and why in a fixed word.
fn nothing(why: &str) -> Value {
    json!({"told": 0, "why": why, "at": crate::sessions::now_rfc3339()})
}

fn said_of(t: &Told) -> Value {
    let b = &t.brief;
    json!({
        "told": b.listed.len(),
        "why": b.text.is_none().then_some("no_notes"),
        "at": crate::sessions::now_rfc3339(),
        "more": b.more + t.found.older,
        "replaced": b.replaced,
        "kept_back": b.kept_back,
        "secret": b.secret,
        "unknown": b.unknown + t.found.unread,
        "in_cloud": t.found.in_cloud,
    })
}

struct Told {
    brief: Brief,
    brain: (String, String),
    found: Found,
}

async fn within_time(
    st: &crate::api::AppState,
    route: String,
    last: Option<(String, String)>,
) -> Result<Told, &'static str> {
    let stop = Arc::new(AtomicBool::new(false));
    let (data, db, personas, s) = (
        crate::registry::data_of(st),
        st.messages.clone(),
        st.personas.clone(),
        stop.clone(),
    );
    let work = tokio::task::spawn_blocking(move || {
        let brain = crate::seat_brain::Brains::read(&data, &db).bound(&route);
        let (uid, title) = brain_ok(&brain)?;
        let root = crate::brain_note::library()?;
        let folder = crate::registry::brain_folder(&root, &route)?;
        let found = find(&root, &folder, now_ms(), &s)?;
        let row = |id: &str| db.brain_note(id).map_err(|_| "records_unreadable");
        let names = || {
            let all = crate::personas::shown_cards(personas.as_ref());
            all.into_iter().map(|c| (c.uid, c.name)).collect()
        };
        put_together(found, (uid, title), last, &row, &names)
    });
    // one wake-up at the end of one start's reading: no periodic timer (ADR 0005 named exception)
    #[allow(clippy::disallowed_methods)]
    let got = tokio::time::timeout(WAIT, work).await;
    match got {
        Ok(r) => r.unwrap_or(Err("failed")),
        // the reading ends at the next file it looks at; what comes of it is not used
        Err(_) => {
            stop.store(true, Ordering::SeqCst);
            Err("too_slow")
        }
    }
}

/// The brain's uid and title, when it is one to read now.
fn brain_ok(b: &Value) -> Result<(String, String), &'static str> {
    match (&b["archived"], b["why"].as_str()) {
        (Value::Bool(true), _) => return Err("brain_archived"),
        (_, None) => {}
        (_, Some(why)) => {
            let known = [
                "brains_unreadable",
                "archive_unreadable",
                "brain_not_listed",
            ];
            return Err(known.into_iter().find(|k| *k == why).unwrap_or("failed"));
        }
    }
    let of = |k: &str| b[k].as_str().unwrap_or_default().to_owned();
    Ok((of("uid"), of("name")))
}

fn put_together(
    found: Found,
    brain: (String, String),
    last: Option<(String, String)>,
    row: &dyn Fn(&str) -> Result<Option<aib_store::BrainNote>, &'static str>,
    personas: &dyn Fn() -> BTreeMap<String, String>,
) -> Result<Told, &'static str> {
    let mut shelf = Shelf::default();
    let mut found = found;
    let mut notes: Vec<(&OneFile, Read, Option<aib_store::BrainNote>)> = Vec::new();
    for f in &found.files {
        let Ok(note) = read_note(&f.text) else {
            found.unread += 1;
            continue;
        };
        shelf.put(&f.path, &f.text);
        // aibd's own record of it, by the id in its head: held against its content in `brief`
        let rec = note.note_id().map(row).transpose()?.flatten();
        notes.push((f, note, rec));
    }
    let names = if notes.iter().any(|(_, _, r)| r.is_some()) {
        personas()
    } else {
        BTreeMap::new()
    };
    let items: Vec<Item<'_>> = notes
        .iter()
        .map(|(f, note, rec)| Item {
            note,
            name: Some(&f.stem),
            file_ms: Some(f.changed_ms),
            // who wrote it as which persona is aibd's record's to say, not the file's
            persona: rec
                .as_ref()
                .and_then(|r| names.get(r.persona_uid.as_ref()?))
                .map(String::as_str),
            record: rec.as_ref().map(|r| Record {
                seat: &r.seat_id,
                sha256: &r.sha256,
                replaces: &[],
                // nobody looks notes over in aib yet: no row says so
                approved: false,
                taken_back: r.deleted_at.is_some(),
            }),
        })
        .collect();
    let title_of = |uid: &str| {
        let twice = found.twice.contains(uid);
        shelf.title_of(uid).filter(|_| !twice)
    };
    let before = last.filter(|(uid, _)| *uid != brain.0).map(|(_, t)| t);
    let hours = crate::display::display_tz()["offset_hours"]
        .as_i64()
        .unwrap_or(8);
    let brief = (0..5)
        .find_map(|_| {
            let mark = mark().ok()?;
            let ask = Ask {
                brain_uid: &brain.0,
                brain_title: &brain.1,
                before: before.as_deref(),
                mark: &mark,
                now_ms: now_ms(),
                zone_min: hours * 60,
                title_of: &title_of,
                secret: &secret,
            };
            // a mark that a note happens to have in it: another one
            brief(&ask, &items).ok()
        })
        .ok_or("no_mark")?;
    drop(items);
    drop(notes);
    Ok(Told {
        brief,
        brain,
        found,
    })
}

/// Eight of `a-z 0-9` from the system's random source: no note written before can have them.
fn mark() -> Result<String, &'static str> {
    const ABC: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|_| "no_mark")?;
    Ok(b.iter()
        .map(|x| char::from(ABC[usize::from(x % 32)]))
        .collect())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Whether words hold what looks like a password or a key; a note with one is not told at all.
/// A git commit, a sha256 and a long name with dashes are none.
pub fn secret(t: &str) -> bool {
    static NAMED: std::sync::OnceLock<Option<regex::Regex>> = std::sync::OnceLock::new();
    let named = NAMED.get_or_init(|| {
        regex::Regex::new(
            r#"(?i)(pass(word|wd|phrase)?|pwd|secret|token|(api|access|private)[ _-]?key|密碼|金鑰|口令|パスワード|비밀번호)["'`*]*\s*(=>|[:=：])\s*["'`*]*([!-~]{6,})"#,
        )
        .ok()
    });
    // no rule: no note goes out
    let Some(named) = named else { return true };
    if t.contains("PRIVATE KEY") {
        return true;
    }
    let named_one = named.captures_iter(t).any(|c| {
        let v = c.get(5).map_or("", |v| v.as_str());
        // a value, not a word of a sentence or a web address
        !v.contains("://") && v.chars().any(|c| !c.is_ascii_alphabetic())
    });
    named_one
        || t.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))
            .filter(|w| w.len() >= 14 && crate::chat_keep::secretish(w))
            .any(|w| {
                let known = [
                    "sk-", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "xox", "AKIA", "eyJ",
                ];
                let has = |f: fn(&char) -> bool| w.chars().any(|c| f(&c));
                known.iter().any(|k| w.starts_with(k))
                    || (has(char::is_ascii_uppercase)
                        && has(char::is_ascii_lowercase)
                        && has(char::is_ascii_digit))
            })
}

/// One file of the brain, read.
struct OneFile {
    /// From the brain's folder, `/` between.
    path: String,
    stem: String,
    changed_ms: i64,
    text: String,
}

/// What is in the brain's two places.
#[derive(Default)]
struct Found {
    files: Vec<OneFile>,
    /// Names too old to be opened.
    older: usize,
    /// Not one that can be read: too large, no text, a link.
    unread: usize,
    /// The cloud has not put them here; they are not asked for.
    in_cloud: usize,
    /// Uids that are the name of two files.
    twice: BTreeSet<String>,
}

/// The time a name says: a uid's, or `20261222-063000-…`'s. None for one that is still to come:
/// a word of six letters is a uid of a far year.
fn name_ms(stem: &str, now: i64) -> Option<i64> {
    let old = || {
        let d = |r: std::ops::Range<usize>| stem.get(r);
        let s = format!(
            "{}-{}-{}T{}:{}:{}Z",
            d(0..4)?,
            d(4..6)?,
            d(6..8)?,
            d(9..11)?,
            d(11..13)?,
            d(13..15)?
        );
        (d(8..9)? == "-" && d(15..16)? == "-").then_some(s)
    };
    crate::note_fmt::uid_ms(stem)
        .or_else(|| crate::note_fmt::ms_of(&old()?))
        .filter(|t| *t <= now.saturating_add(AHEAD_MS))
}

/// The newest notes of the brain at `folder` in the library `root`.
fn find(root: &Path, folder: &str, now: i64, stop: &AtomicBool) -> Result<Found, &'static str> {
    let brain = os::Dir::open(root, folder)?;
    let mut out = Found::default();
    // (when, where, its name)
    let mut names: Vec<(i64, usize, String)> = Vec::new();
    let mut places: Vec<(String, os::Dir)> = vec![(String::new(), brain)];
    if let Some(all) = places[0].1.sub(crate::brain_note::FOLDER) {
        for month in all.names(NAMES_MAX)? {
            if let Some(d) = all.sub(&month) {
                places.push((format!("{}/{month}/", crate::brain_note::FOLDER), d));
            }
        }
    }
    let mut stems: BTreeSet<String> = BTreeSet::new();
    for (at, (_, d)) in places.iter().enumerate() {
        for name in d.names(NAMES_MAX)? {
            if stop.load(Ordering::SeqCst) {
                return Err("too_slow");
            }
            let hidden = name.strip_prefix('.');
            let cloud = hidden.and_then(|n| n.strip_suffix(".md.icloud"));
            out.in_cloud += usize::from(cloud.is_some());
            let Some(stem) = name.strip_suffix(".md").filter(|_| hidden.is_none()) else {
                continue;
            };
            if crate::note_fmt::uid_ok(stem) && !stems.insert(stem.to_owned()) {
                out.twice.insert(stem.to_owned());
            }
            let when = name_ms(stem, now).or_else(|| d.changed_ms(&name));
            names.push((when.unwrap_or(i64::MIN), at, name));
            if names.len() > NAMES_MAX {
                return Err("too_many_files");
            }
        }
    }
    names.sort_by(|a, b| b.cmp(a));
    out.older = names.len().saturating_sub(OPEN_MAX);
    for (_, at, name) in names.into_iter().take(OPEN_MAX) {
        if stop.load(Ordering::SeqCst) {
            return Err("too_slow");
        }
        let (place, d) = &places[at];
        match d.read(&name) {
            Ok((changed_ms, text)) => out.files.push(OneFile {
                path: format!("{place}{name}"),
                stem: name.trim_end_matches(".md").to_owned(),
                changed_ms,
                text,
            }),
            Err(Entry::Placeholder) => out.in_cloud += 1,
            Err(_) => out.unread += 1,
        }
    }
    Ok(out)
}

fn pieces(rel: &str) -> Result<Vec<&str>, &'static str> {
    if !aib_store::brain_notes::rel_path_ok(rel) {
        return Err("brain_path_unsafe");
    }
    Ok(rel.split('/').collect())
}

/// Folders and files by an open folder of theirs, so that none on the way can be made a link in
/// between.
#[cfg(unix)]
mod os {
    use super::{pieces, Entry, FILE_MAX};
    use crate::seat_carry::at;
    use nix::fcntl::{openat, AtFlags, OFlag};
    use nix::sys::stat::{fstatat, FileStat, Mode, SFlag};
    use std::io::Read;
    use std::os::fd::OwnedFd;
    use std::path::Path;

    pub struct Dir(OwnedFd);

    #[cfg(target_os = "macos")]
    fn in_cloud(s: &FileStat) -> bool {
        // SF_DATALESS: iCloud keeps the name here and not the words; reading would fetch them
        s.st_flags & 0x4000_0000 != 0
    }
    #[cfg(not(target_os = "macos"))]
    fn in_cloud(_: &FileStat) -> bool {
        false
    }

    fn ms(s: &FileStat) -> i64 {
        // (narrower than i64 on some systems)
        #[allow(clippy::useless_conversion)]
        let (secs, nanos) = (i64::from(s.st_mtime), i64::from(s.st_mtime_nsec));
        secs.saturating_mul(1000).saturating_add(nanos / 1_000_000)
    }

    impl Dir {
        pub fn open(root: &Path, rel: &str) -> Result<Dir, &'static str> {
            let flags = OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_RDONLY | OFlag::O_CLOEXEC;
            let mut d =
                nix::fcntl::open(root, flags, Mode::empty()).map_err(|_| "brain_root_missing")?;
            for p in pieces(rel)? {
                d = at::dir(&d, p, false).map_err(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => "brain_folder_missing",
                    _ => "brain_path_unsafe",
                })?;
            }
            Ok(Dir(d))
        }

        /// A folder in it; none when it is not there or is a link.
        pub fn sub(&self, name: &str) -> Option<Dir> {
            at::dir(&self.0, name, false).ok().map(Dir)
        }

        /// The names in it, at most one more than `max`.
        pub fn names(&self, max: usize) -> Result<Vec<String>, &'static str> {
            let bad = "brain_folder_unreadable";
            let fd = self.0.try_clone().map_err(|_| bad)?;
            let mut d = nix::dir::Dir::from_fd(fd).map_err(|_| bad)?;
            let mut out = Vec::new();
            for e in d.iter() {
                let e = e.map_err(|_| bad)?;
                match e.file_name().to_str() {
                    Ok("." | "..") | Err(_) => {}
                    Ok(n) => out.push(n.to_owned()),
                }
                if out.len() > max {
                    break;
                }
            }
            Ok(out)
        }

        fn stat(&self, name: &str) -> Option<FileStat> {
            fstatat(&self.0, name, AtFlags::AT_SYMLINK_NOFOLLOW).ok()
        }

        pub fn changed_ms(&self, name: &str) -> Option<i64> {
            self.stat(name).as_ref().map(ms)
        }

        /// A plain file's time and words.
        pub fn read(&self, name: &str) -> Result<(i64, String), Entry> {
            let s = self.stat(name).ok_or(Entry::Plain)?;
            let kind = SFlag::from_bits_truncate(s.st_mode) & SFlag::S_IFMT;
            if kind == SFlag::S_IFLNK {
                return Err(Entry::Link);
            }
            if in_cloud(&s) {
                return Err(Entry::Placeholder);
            }
            // (a pipe would hold the open)
            let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
            let f = openat(&self.0, name, flags, Mode::empty()).map_err(|_| Entry::Plain)?;
            let f = std::fs::File::from(f);
            if !f.metadata().is_ok_and(|m| m.is_file()) {
                return Err(Entry::Plain);
            }
            let mut b = Vec::new();
            let max = FILE_MAX as u64;
            f.take(max + 1)
                .read_to_end(&mut b)
                .map_err(|_| Entry::Plain)?;
            let text = String::from_utf8(b).map_err(|_| Entry::Plain)?;
            (text.len() <= FILE_MAX)
                .then_some((ms(&s), text))
                .ok_or(Entry::Plain)
        }
    }
}

/// No folder can be held open by handle here: each piece is looked at, and a file is looked at
/// again once it is open.
#[cfg(not(unix))]
mod os {
    use super::{pieces, Entry, FILE_MAX};
    use std::io::Read;
    use std::path::{Path, PathBuf};

    pub struct Dir(PathBuf);

    fn folder(p: &Path) -> bool {
        std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
    }

    fn ms(m: &std::fs::Metadata) -> i64 {
        m.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
    }

    impl Dir {
        pub fn open(root: &Path, rel: &str) -> Result<Dir, &'static str> {
            if !folder(root) {
                return Err("brain_root_missing");
            }
            let mut d = root.to_path_buf();
            for p in pieces(rel)? {
                d.push(p);
                if !folder(&d) {
                    return Err("brain_folder_missing");
                }
            }
            Ok(Dir(d))
        }

        pub fn sub(&self, name: &str) -> Option<Dir> {
            let p = self.0.join(name);
            folder(&p).then_some(Dir(p))
        }

        pub fn names(&self, max: usize) -> Result<Vec<String>, &'static str> {
            let all = std::fs::read_dir(&self.0).map_err(|_| "brain_folder_unreadable")?;
            Ok(all
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .take(max + 1)
                .collect())
        }

        pub fn changed_ms(&self, name: &str) -> Option<i64> {
            std::fs::symlink_metadata(self.0.join(name))
                .ok()
                .as_ref()
                .map(ms)
        }

        pub fn read(&self, name: &str) -> Result<(i64, String), Entry> {
            let p = self.0.join(name);
            let plain = || match std::fs::symlink_metadata(&p) {
                Ok(m) if m.is_file() => match crate::merge_notes::classify(name, &m) {
                    Entry::Plain => Ok(ms(&m)),
                    other => Err(other),
                },
                Ok(m) if m.file_type().is_symlink() => Err(Entry::Link),
                _ => Err(Entry::Plain),
            };
            plain()?;
            let f = std::fs::File::open(&p).map_err(|_| Entry::Plain)?;
            let mut b = Vec::new();
            f.take(FILE_MAX as u64 + 1)
                .read_to_end(&mut b)
                .map_err(|_| Entry::Plain)?;
            // still no link, and still in the folder it was looked for in
            let at = plain()?;
            if !folder(&self.0) {
                return Err(Entry::Link);
            }
            let text = String::from_utf8(b).map_err(|_| Entry::Plain)?;
            (text.len() <= FILE_MAX)
                .then_some((at, text))
                .ok_or(Entry::Plain)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_921_000_000; // 2026-12-22T06:30:00Z, the uid 3n1620

    fn go(root: &Path) -> Result<Found, &'static str> {
        find(root, "fld_a", NOW, &AtomicBool::new(false))
    }

    fn library() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("fld_a");
        std::fs::create_dir_all(a.join("AIB-notes").join("2026-12")).unwrap();
        (d, a)
    }

    #[test]
    fn the_newest_by_name_are_opened_from_both_places() {
        let (d, a) = library();
        let old = a.join("AIB-notes").join("2026-12");
        std::fs::write(a.join("3n1620.md"), "一").unwrap();
        std::fs::write(old.join("20261222-062000-08de5-abc123.md"), "二").unwrap();
        // a word of six letters is no uid of now: it goes by its file's time, which is today's
        std::fs::write(a.join("readme.md"), "三").unwrap();
        std::fs::write(a.join("pic.png"), "x").unwrap();
        std::fs::write(a.join(".hid.md"), "x").unwrap();
        std::fs::write(a.join(".away.md.icloud"), "x").unwrap();
        std::fs::write(a.join("壞.md"), [0xff, 0xfe]).unwrap();
        std::fs::create_dir(a.join("folder.md")).unwrap();
        let f = go(d.path()).unwrap();
        let mut got: Vec<(&str, &str)> = f
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.text.as_str()))
            .collect();
        got.sort_unstable();
        assert_eq!(
            got,
            [
                ("3n1620.md", "一"),
                ("AIB-notes/2026-12/20261222-062000-08de5-abc123.md", "二"),
                ("readme.md", "三"),
            ]
        );
        assert_eq!((f.in_cloud, f.unread, f.older), (1, 2, 0));
        assert_eq!(name_ms("3n1620", NOW), Some(NOW));
        assert_eq!(
            name_ms("20261222-062000-08de5-abc123", NOW),
            Some(NOW - 600_000)
        );
        for none in ["readme", "20261322-062000-x", "2026-12-22", "字", ""] {
            assert_eq!(name_ms(none, NOW), None, "reason: a_time_made_up {none}");
        }
    }

    #[test]
    fn only_so_many_are_opened_and_one_uid_twice_is_known() {
        let (d, a) = library();
        let old = a.join("AIB-notes").join("2026-12");
        for i in 0..OPEN_MAX + 5 {
            let secs = i64::try_from(i).unwrap();
            let uid = crate::note_fmt::Uids::default()
                .new_at(NOW - secs * 1000)
                .unwrap();
            std::fs::write(a.join(format!("{uid}.md")), i.to_string()).unwrap();
        }
        std::fs::write(old.join("3n1620.md"), "又").unwrap();
        let f = go(d.path()).unwrap();
        assert_eq!((f.files.len(), f.older), (OPEN_MAX, 6));
        assert_eq!(f.files[0].stem, "3n1620");
        assert_eq!(f.twice.iter().collect::<Vec<_>>(), ["3n1620"]);
        // told to stop: at once, and nothing half read is given
        let stop = AtomicBool::new(true);
        assert_eq!(
            find(d.path(), "fld_a", NOW, &stop).map(|_| ()),
            Err("too_slow")
        );
        for (folder, why) in [
            ("fld_b", "brain_folder_missing"),
            ("../x", "brain_path_unsafe"),
        ] {
            let r = find(d.path(), folder, NOW, &AtomicBool::new(false));
            assert_eq!(r.map(|_| ()), Err(why));
        }
    }

    #[test]
    fn a_brain_not_to_be_read_now_says_why() {
        let b = |archived: Value, why: Value| json!({"uid": "brk_1", "name": null, "archived": archived, "why": why});
        assert_eq!(
            brain_ok(&b(json!(false), Value::Null)),
            Ok(("brk_1".into(), String::new()))
        );
        assert_eq!(
            brain_ok(&b(json!(true), Value::Null)),
            Err("brain_archived")
        );
        assert_eq!(
            brain_ok(&b(Value::Null, json!("archive_unreadable"))),
            Err("archive_unreadable")
        );
        assert_eq!(
            brain_ok(&b(json!(false), json!("brain_not_listed"))),
            Err("brain_not_listed")
        );
    }

    #[test]
    fn only_a_brand_the_record_has_may_be_told() {
        let k = Kept {
            brands: vec!["claude".into()],
            ..Kept::default()
        };
        assert_eq!(may_be_told(Ok(None), "claude"), Ok(k.clone()));
        assert_eq!(may_be_told(Ok(Some(k.clone())), "claude"), Ok(k.clone()));
        assert_eq!(
            may_be_told(Ok(Some(k.clone())), "codex"),
            Err((Some(k), "other_brand"))
        );
        assert_eq!(
            may_be_told(Err(()), "claude"),
            Err((None, "record_unreadable"))
        );
    }

    /// (All of them made up here.)
    #[test]
    fn what_looks_like_a_key_is_one_and_what_does_not_is_not() {
        for yes in [
            "password: hunter2-hunter2",
            "密碼：a1b2c3d4",
            "API_KEY=\"0f9e8d7c6b5a\"",
            "設定 `token` = abc123def456",
            "-----BEGIN OPENSSH PRIVATE KEY-----",
            concat!("用 sk-", "abcdefghijklmnopqrstuvwx 測"),
            "Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3Ab3",
        ] {
            assert!(secret(yes), "reason: let_out {yes}");
        }
        for no in [
            "密碼：之後再改",
            "token 用完了，password 欄位要改成必填",
            "看 https://example.com/ez2/aib/blob/main/crates/aibd/src/seat_brief.rs#L10",
            "提交 0123456789abcdef0123456789abcdef01234567",
            "claude-wip-brain-notes-1223-and-a-long-name-of-a-branch-with-dashes",
            "token: https://example.com/a1b2c3",
            "secret: rotation",
        ] {
            assert!(!secret(no), "reason: kept_for_nothing {no}");
        }
    }

    #[test]
    fn the_list_says_what_was_told_only_for_a_seat_with_a_brain() {
        let d = tempfile::tempdir().unwrap();
        let k = Kept {
            said: json!({"told": 3}),
            ..Kept::default()
        };
        assert!(keep(d.path(), "seat_a", &k) && keep(d.path(), "seat_b", &k));
        let mut rows = [
            json!({"seat_id": "seat_a", "brain": {"uid": "brk_1"}}),
            json!({"seat_id": "seat_b", "brain": null}),
            json!({"seat_id": "seat_c", "brain": {"uid": "brk_1"}}),
        ];
        fill(&mut rows, d.path());
        assert_eq!(rows[0]["brain_told"]["told"], 3);
        assert_eq!(
            (&rows[1]["brain_told"], &rows[2]["brain_told"]),
            (&Value::Null, &Value::Null)
        );
        assert_eq!(kept(d.path(), "../x"), Err(()));
    }
}
