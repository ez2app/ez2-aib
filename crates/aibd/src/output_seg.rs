//! A session's output in segment files, with no total cap (DECISION-seat-output-no-cap-5b560-1211,
//! Andy 12-11 09:5x; API-seat-output-segments-001c4-1211 r2; PLAN-seat-output-segments-001c4-1211).
//!
//! - Where: `<data>/output.noindex/<session id>/seg-000001.jsonl`, the folder 0700, each file
//!   0600, made with create_new and never through a link; aibd's own data folder, never a seat's.
//! - What: one record per line, `{"n","type","occurred_at","payload"}`, the same `type` and
//!   `payload` a `session.output` / `session.output_closed` event had. `n` counts from 1 per
//!   session, never skips and is never reused; a record that was not written has none. Masked
//!   before it is written ([`crate::secret_mask`]); nothing is masked when read.
//! - A segment ends at [`SEG_BYTES`] or [`SEG_SECS`], whichever comes first, and when both
//!   streams have closed. The events store only says where the segments are: aggregate
//!   `<session id>/output_segments`, `session.output_segment` when a segment opens (`state:
//!   open`) and when it closes (`state: closed` with its last `n`, bytes and sha-256), and
//!   `session.output_paused` / `session.output_resumed` around a disk with less than
//!   [`PAUSE_BELOW`] free.
//! - Read: a closed segment whose bytes no longer give its sha is `changed` (its records are
//!   still given); a segment that was never closed by a session that is not running is `cut`
//!   (aibd stopped, or a write failed): its complete lines read, a half line at its end does not.
//! - Memory: one line-offset table per segment read, at most [`CACHE`] segments kept, so what
//!   aibd holds does not grow with a session's total.
//! - Windows: the same files; create_new without the no-follow flag (not_yet_windows_verified).

use aib_store::{NewEvent, Store};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A segment ends after this many bytes.
pub const SEG_BYTES: u64 = 8 * 1024 * 1024;
/// ... or after this long.
pub const SEG_SECS: Duration = Duration::from_secs(3600);
/// Below this much free on the disk, nothing more is stored (the page warns).
pub const PAUSE_BELOW: u64 = 10 * 1024 * 1024 * 1024;
/// Storing starts again at this much free (2 GiB above the stop, so it does not flap).
pub const RESUME_AT: u64 = 12 * 1024 * 1024 * 1024;
/// The disk is asked again after this many bytes written ...
pub const CHECK_BYTES: u64 = 1024 * 1024;
/// ... or this long.
pub const CHECK_EVERY: Duration = Duration::from_secs(60);
/// The folder under aibd's data folder.
pub const DIR: &str = "output.noindex";
/// Segments whose line tables are kept.
pub const CACHE: usize = 8;
/// The aggregate type of segment events.
pub const AGGREGATE: &str = "session_output_segments";
/// The event type of a segment opened or closed.
pub const SEGMENT: &str = "session.output_segment";
/// Storing stopped: the disk is nearly full.
pub const PAUSED: &str = "session.output_paused";
/// Storing started again.
pub const RESUMED: &str = "session.output_resumed";

/// The segment aggregate of a session.
pub fn aggregate_id(session_id: &str) -> String {
    format!("{session_id}/output_segments")
}

/// The folder all sessions' segments are kept in, beside the store's database.
pub fn root(store: &Store) -> PathBuf {
    store
        .path()
        .parent()
        .map_or_else(|| PathBuf::from(DIR), |p| p.join(DIR))
}

/// A session id that may name a folder: letters, digits, `_` and `-`, 1 to 64 of them.
fn id_ok(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The file name of segment `seg`.
pub fn seg_name(seg: u32) -> String {
    format!("seg-{seg:06}.jsonl")
}

/// A segment file name aibd made (`seg-` six digits `.jsonl`), and nothing else.
fn name_ok(name: &str) -> bool {
    name.len() == 16
        && name.starts_with("seg-")
        && name.ends_with(".jsonl")
        && name[4..10].bytes().all(|b| b.is_ascii_digit())
}

/// Make `p` a folder of our own, 0700, or check the one there is (a real folder, not a link).
fn own_dir(p: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    let b = {
        use std::os::unix::fs::DirBuilderExt;
        let mut b = std::fs::DirBuilder::new();
        b.mode(0o700);
        b
    };
    #[cfg(not(unix))]
    let b = std::fs::DirBuilder::new();
    match b.create(p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let m = std::fs::symlink_metadata(p)?;
            if m.file_type().is_dir() {
                Ok(())
            } else {
                Err(std::io::Error::other("not a folder"))
            }
        }
        Err(e) => Err(e),
    }
}

/// A new file, 0600, never through a link and never over one that is there.
fn create_new(p: &Path) -> std::io::Result<File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);
    }
    o.open(p)
}

/// An existing file to read, never through a link.
fn open_read(p: &Path) -> std::io::Result<File> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(nix::libc::O_NOFOLLOW);
    }
    o.open(p)
}

/// How free space is asked (tests give their own).
pub type FreeFn = Box<dyn Fn(&Path) -> Option<u64> + Send + Sync>;

/// The open segment.
struct Open {
    file: File,
    seg: u32,
    first: i64,
    bytes: u64,
    sha: Sha256,
    opened: Instant,
}

/// Writes one session's records into its segments. Held under the session's output lock.
pub struct Writer {
    store: Arc<Store>,
    session: String,
    dir: PathBuf,
    agg: String,
    /// The segment aggregate's last sequence.
    ev_seq: i64,
    /// The last `n` written.
    n: i64,
    /// The last segment number used.
    seg: u32,
    open: Option<Open>,
    paused: bool,
    checked: Option<Instant>,
    since_check: u64,
    free: FreeFn,
    failed: bool,
}

impl Writer {
    pub fn new(store: Arc<Store>, session: &str) -> Writer {
        let dir = root(&store).join(session);
        Writer::with_free(
            store,
            session,
            dir,
            Box::new(|p: &Path| crate::workspace::free_bytes(p)),
        )
    }

    pub fn with_free(store: Arc<Store>, session: &str, dir: PathBuf, free: FreeFn) -> Writer {
        Writer {
            store,
            session: session.to_owned(),
            dir,
            agg: aggregate_id(session),
            ev_seq: 0,
            n: 0,
            seg: 0,
            open: None,
            paused: false,
            checked: None,
            since_check: 0,
            free,
            failed: false,
        }
    }

    /// The last `n` written (0: none yet).
    pub fn last(&self) -> i64 {
        self.n
    }

    fn event(&mut self, kind: &str, payload: Value) {
        let seq = self.ev_seq + 1;
        let ev = NewEvent {
            event_id: crate::sessions::new_id("ev_")
                .unwrap_or_else(|_| format!("ev_{}_{seq}", self.agg)),
            aggregate_type: AGGREGATE.into(),
            aggregate_id: self.agg.clone(),
            sequence: seq,
            event_type: kind.into(),
            correlation_id: None,
            occurred_at: crate::sessions::now_rfc3339(),
            payload,
        };
        match self.store.append(vec![ev]) {
            Ok(_) => self.ev_seq = seq,
            Err(e) => {
                tracing::error!(session = %self.session, error = %e, "output segment event write failed")
            }
        }
    }

    /// Ask the disk when it is time; stop or start storing across the bounds.
    fn check_disk(&mut self) {
        let due = match self.checked {
            None => true,
            Some(t) => self.since_check >= CHECK_BYTES || t.elapsed() >= CHECK_EVERY,
        };
        if !due {
            return;
        }
        self.checked = Some(Instant::now());
        self.since_check = 0;
        let at = if self.dir.exists() {
            self.dir.clone()
        } else {
            self.dir
                .parent()
                .map_or_else(|| self.dir.clone(), Path::to_path_buf)
        };
        // a disk that cannot be asked is not taken as full
        let Some(free) = (self.free)(&at) else {
            return;
        };
        let gib = free / (1024 * 1024 * 1024);
        if !self.paused && free < PAUSE_BELOW {
            self.close();
            self.paused = true;
            self.event(PAUSED, json!({"id": self.session, "free_gib": gib}));
        } else if self.paused && free >= RESUME_AT {
            self.paused = false;
            self.event(RESUMED, json!({"id": self.session, "free_gib": gib}));
        }
    }

    /// Open the next segment.
    fn open_next(&mut self) -> bool {
        let seg = self.seg + 1;
        let made = self
            .dir
            .parent()
            .map_or(Ok(()), own_dir)
            .and_then(|()| own_dir(&self.dir))
            .and_then(|()| create_new(&self.dir.join(seg_name(seg))));
        match made {
            Ok(file) => {
                self.seg = seg;
                let first = self.n + 1;
                self.open = Some(Open {
                    file,
                    seg,
                    first,
                    bytes: 0,
                    sha: Sha256::new(),
                    opened: Instant::now(),
                });
                self.event(
                    SEGMENT,
                    json!({"id": self.session, "seg": seg, "file": seg_name(seg), "first": first,
                        "state": "open", "from": crate::sessions::now_rfc3339()}),
                );
                true
            }
            Err(e) => {
                if !self.failed {
                    tracing::error!(session = %self.session, error = %e, "output segment not made");
                }
                self.failed = true;
                false
            }
        }
    }

    /// Close the open segment (if any): synced, and its end said in the events.
    pub fn close(&mut self) {
        let Some(o) = self.open.take() else {
            return;
        };
        let _ = o.file.sync_all();
        let sha = crate::picks_sign::hex(&o.sha.finalize());
        self.event(
            SEGMENT,
            json!({"id": self.session, "seg": o.seg, "file": seg_name(o.seg), "first": o.first,
                "last": self.n, "bytes": o.bytes, "sha": sha, "state": "closed",
                "to": crate::sessions::now_rfc3339()}),
        );
    }

    /// Write one record; its `n`, or `None` when it was not stored (the disk is nearly full, or
    /// the write failed: it then has no `n`).
    pub fn append(&mut self, kind: &str, payload: Value) -> Option<i64> {
        self.append_then(kind, payload, |_| ())
    }

    /// [`Self::append`], `before` told the record's `n` just before the record is written (b58db
    /// 12-15: what goes beside a record is there before any reader can see the record). Not told
    /// when the record is not stored at all (paused, no segment).
    pub fn append_then(
        &mut self,
        kind: &str,
        payload: Value,
        before: impl FnOnce(i64),
    ) -> Option<i64> {
        self.check_disk();
        if self.paused {
            return None;
        }
        if self
            .open
            .as_ref()
            .is_some_and(|o| o.bytes >= SEG_BYTES || o.opened.elapsed() >= SEG_SECS)
        {
            self.close();
        }
        if self.open.is_none() && !self.open_next() {
            return None;
        }
        let n = self.n + 1;
        let mut rec = json!({"n": n, "type": kind, "occurred_at": crate::sessions::now_rfc3339(),
            "payload": payload})
        .to_string();
        rec.push('\n');
        let o = self.open.as_mut()?;
        before(n);
        match o.file.write_all(rec.as_bytes()) {
            Ok(()) => {
                o.sha.update(rec.as_bytes());
                let len = u64::try_from(rec.len()).unwrap_or(u64::MAX);
                o.bytes = o.bytes.saturating_add(len);
                self.since_check = self.since_check.saturating_add(len);
                self.n = n;
                let seg = o.seg;
                crate::events_push::output_grew(&self.session, n, seg);
                Some(n)
            }
            Err(e) => {
                if !self.failed {
                    tracing::error!(session = %self.session, error = %e, "output segment write failed");
                }
                self.failed = true;
                // take back what part of the line went in; if that fails too, leave the segment
                // unclosed (it reads as `cut`) and go on in a new one
                if o.file.set_len(o.bytes).is_err() {
                    self.open = None;
                }
                None
            }
        }
    }
}

/// One segment as the events say.
#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub seg: u32,
    pub file: String,
    pub first: i64,
    pub from: String,
    /// Set when it was closed.
    pub closed: Option<Closed>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Closed {
    pub last: i64,
    pub bytes: u64,
    pub sha: String,
    pub to: String,
}

/// What the events say of a session's segments: the segments in order, and the last
/// paused / resumed (`Some((paused, free_gib))`).
pub struct Told {
    pub segs: Vec<Meta>,
    pub store: Option<(bool, u64)>,
}

/// Read a session's segment events. `Ok(None)`: it has none (an old session, or it said nothing).
pub fn told(store: &Store, session_id: &str) -> aib_store::Result<Option<Told>> {
    let agg = aggregate_id(session_id);
    let mut segs: Vec<Meta> = Vec::new();
    let mut st = None;
    let mut after = 0;
    loop {
        let evs = store.events_of(&agg, after, 1000)?;
        let Some(last) = evs.last() else { break };
        after = last.sequence;
        for e in &evs {
            let p = &e.payload;
            match e.event_type.as_str() {
                SEGMENT => {
                    let seg = p["seg"]
                        .as_u64()
                        .and_then(|s| u32::try_from(s).ok())
                        .unwrap_or(0);
                    let file = p["file"].as_str().unwrap_or_default().to_owned();
                    if seg == 0 || !name_ok(&file) {
                        continue;
                    }
                    match p["state"].as_str() {
                        Some("open") => segs.push(Meta {
                            seg,
                            file,
                            first: p["first"].as_i64().unwrap_or(0),
                            from: p["from"].as_str().unwrap_or_default().to_owned(),
                            closed: None,
                        }),
                        Some("closed") => {
                            if let Some(m) = segs.iter_mut().find(|m| m.seg == seg) {
                                m.closed = Some(Closed {
                                    last: p["last"].as_i64().unwrap_or(0),
                                    bytes: p["bytes"].as_u64().unwrap_or(0),
                                    sha: p["sha"].as_str().unwrap_or_default().to_owned(),
                                    to: p["to"].as_str().unwrap_or_default().to_owned(),
                                });
                            }
                        }
                        _ => {}
                    }
                }
                PAUSED => st = Some((true, p["free_gib"].as_u64().unwrap_or(0))),
                RESUMED => st = Some((false, p["free_gib"].as_u64().unwrap_or(0))),
                _ => {}
            }
        }
    }
    if segs.is_empty() && st.is_none() {
        return Ok(None);
    }
    segs.sort_by_key(|m| m.seg);
    Ok(Some(Told { segs, store: st }))
}

/// Where a session's output is kept ([`kept`]).
pub enum Kept<T> {
    /// In its segment files.
    Segments(PathBuf, Told),
    /// In its events (an older aibd's session, or nothing said yet): what `old` read.
    Events(T),
}

/// Where the session's output is, `old` reading its events when no segment is told. Asked again
/// after `old`: a segment is told before its first line and before the event that its stream
/// ended, so a session whose first segment came while `old` read has that end among its events
/// and no line; its segments are read then, or a quick program's output would be lost.
pub fn kept<T>(
    store: &Store,
    session_id: &str,
    old: impl FnOnce() -> aib_store::Result<T>,
) -> aib_store::Result<Kept<T>> {
    let Some(dir) = session_dir(store, session_id) else {
        return old().map(Kept::Events);
    };
    if let Some(t) = told(store, session_id)? {
        return Ok(Kept::Segments(dir, t));
    }
    let events = old()?;
    Ok(match told(store, session_id)? {
        Some(t) => Kept::Segments(dir, t),
        None => Kept::Events(events),
    })
}

/// A segment file's complete lines: where each starts, and the sha of all of them.
#[derive(Clone)]
struct Index {
    path: PathBuf,
    /// Bytes of complete lines read so far.
    len: u64,
    modified: Option<std::time::SystemTime>,
    offsets: Vec<u64>,
    sha: Sha256,
    /// The bytes after the last complete line, not yet a line.
    tail: Vec<u8>,
}

static CACHE_IX: Mutex<Vec<Index>> = Mutex::new(Vec::new());

/// The index of `path` as it is now: from the cache, read on from where it stopped while the file
/// only grew, or read again from its start.
fn index_of(path: &Path, closed: bool) -> std::io::Result<Index> {
    let mut f = open_read(path)?;
    let md = f.metadata()?;
    let size = md.len();
    let modified = md.modified().ok();
    let cached = {
        let mut c = CACHE_IX.lock().unwrap_or_else(|e| e.into_inner());
        let at = c.iter().position(|i| i.path == path);
        at.map(|i| c.remove(i))
    };
    let mut ix = match cached {
        // a closed segment is never written again: any change to it is read from its start
        Some(i)
            if size >= i.len + u64::try_from(i.tail.len()).unwrap_or(0)
                && (!closed || i.modified == modified) =>
        {
            i
        }
        _ => Index {
            path: path.to_path_buf(),
            len: 0,
            modified: None,
            offsets: Vec::new(),
            sha: Sha256::new(),
            tail: Vec::new(),
        },
    };
    let from = ix.len + u64::try_from(ix.tail.len()).unwrap_or(0);
    if size > from {
        f.seek(SeekFrom::Start(from))?;
        let mut buf = Vec::new();
        f.take(size - from).read_to_end(&mut buf)?;
        let mut pending = std::mem::take(&mut ix.tail);
        pending.extend_from_slice(&buf);
        let mut start = 0usize;
        for (i, b) in pending.iter().enumerate() {
            if *b == b'\n' {
                ix.offsets
                    .push(ix.len + u64::try_from(start).unwrap_or(u64::MAX));
                ix.sha.update(&pending[start..=i]);
                start = i + 1;
            }
        }
        ix.len += u64::try_from(start).unwrap_or(u64::MAX);
        ix.tail = pending[start..].to_vec();
    }
    ix.modified = modified;
    let mut c = CACHE_IX.lock().unwrap_or_else(|e| e.into_inner());
    c.push(ix.clone());
    let over = c.len().saturating_sub(CACHE);
    c.drain(..over);
    Ok(ix)
}

/// A segment's state for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Open,
    Closed,
    Cut,
    Changed,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Open => "open",
            State::Closed => "closed",
            State::Cut => "cut",
            State::Changed => "changed",
        }
    }
}

/// A segment as it reads now.
pub struct Seg {
    pub meta: Meta,
    pub state: State,
    /// Its records: `first ..= last` (`last < first`: none).
    pub last: i64,
    pub bytes: u64,
}

/// A closed segment's check: its size and time when checked, whether its bytes give the sha and
/// the last `n` it was closed with, and its complete lines. A closed segment is read through once
/// to be checked, and again only when its size or time changes (a long session's read does not
/// read every segment).
#[derive(Clone, Copy)]
struct Checked {
    size: u64,
    modified: Option<std::time::SystemTime>,
    same: bool,
    lines: i64,
    bytes: u64,
}

static CHECKED: Mutex<Vec<(PathBuf, Checked)>> = Mutex::new(Vec::new());
/// Closed segments whose check is kept (a few bytes each).
const CHECKED_MAX: usize = 4096;

/// Check a closed segment (from [`CHECKED`] while its size and time are the same).
fn check(path: &Path, m: &Meta, c: &Closed) -> Option<Checked> {
    let md = std::fs::symlink_metadata(path).ok()?;
    let (size, modified) = (md.len(), md.modified().ok());
    {
        let k = CHECKED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, x)) = k.iter().find(|(p, _)| p == path) {
            if x.size == size && x.modified == modified {
                return Some(*x);
            }
        }
    }
    let ix = index_of(path, true).ok()?;
    let lines = i64::try_from(ix.offsets.len()).unwrap_or(i64::MAX);
    let same = ix.tail.is_empty()
        && ix.len == c.bytes
        && crate::picks_sign::hex(&ix.sha.clone().finalize()) == c.sha
        && c.last == m.first + lines - 1;
    let x = Checked {
        size,
        modified,
        same,
        lines,
        bytes: ix.len,
    };
    let mut k = CHECKED.lock().unwrap_or_else(|e| e.into_inner());
    k.retain(|(p, _)| p != path);
    if k.len() >= CHECKED_MAX {
        k.drain(..CHECKED_MAX / 2);
    }
    k.push((path.to_path_buf(), x));
    Some(x)
}

/// Read the segments of a session: each one's state and the `n` it holds. `live`: the session is
/// running (its last unclosed segment is `open`, not `cut`).
pub fn segments(dir: &Path, told: &Told, live: bool) -> Vec<Seg> {
    let count = told.segs.len();
    told.segs
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let path = dir.join(&m.file);
            let (state, lines, bytes) = match &m.closed {
                Some(c) => match check(&path, m, c) {
                    Some(x) if x.same => (State::Closed, x.lines, x.bytes),
                    Some(x) => (State::Changed, x.lines, x.bytes),
                    None => (State::Changed, 0, 0),
                },
                None => {
                    let ix = index_of(&path, false).ok();
                    let lines = ix
                        .as_ref()
                        .map_or(0, |x| i64::try_from(x.offsets.len()).unwrap_or(i64::MAX));
                    let bytes = ix.as_ref().map_or(0, |x| x.len);
                    let state = if live && i + 1 == count {
                        State::Open
                    } else {
                        State::Cut
                    };
                    (state, lines, bytes)
                }
            };
            Seg {
                meta: m.clone(),
                state,
                last: m.first + lines - 1,
                bytes,
            }
        })
        .collect()
}

/// The records `n` in `lo ..= hi` from the segments, oldest first, as the output route gives them.
pub fn records(dir: &Path, segs: &[Seg], lo: i64, hi: i64) -> Vec<Value> {
    let mut out = Vec::new();
    for s in segs {
        let (a, b) = (lo.max(s.meta.first), hi.min(s.last));
        if a > b {
            continue;
        }
        let path = dir.join(&s.meta.file);
        let Ok(ix) = index_of(&path, s.meta.closed.is_some()) else {
            continue;
        };
        let at = |n: i64| usize::try_from(n - s.meta.first).ok();
        let (Some(ia), Some(ib)) = (at(a), at(b)) else {
            continue;
        };
        // the file may hold fewer lines than when it was listed (changed since): read what is there
        let ib = ib.min(ix.offsets.len().saturating_sub(1));
        if ix.offsets.is_empty() || ia > ib {
            continue;
        }
        let start = ix.offsets[ia];
        let end = ix.offsets.get(ib + 1).copied().unwrap_or(ix.len);
        let Ok(mut f) = open_read(&path) else {
            continue;
        };
        let mut buf = vec![0u8; usize::try_from(end - start).unwrap_or(0)];
        if f.seek(SeekFrom::Start(start)).is_err() || f.read_exact(&mut buf).is_err() {
            continue;
        }
        for (k, line) in buf.split(|b| *b == b'\n').take(ib - ia + 1).enumerate() {
            let n = a + i64::try_from(k).unwrap_or(0);
            out.push(item(line, n, s.meta.seg));
        }
    }
    out
}

/// One record as the output route gives it: `n` and `sequence` are where it is in its segment
/// (a record whose own `n` differs, or that is not a record, is given as a cut stdout line).
fn item(line: &[u8], n: i64, seg: u32) -> Value {
    match serde_json::from_slice::<Value>(line) {
        Ok(v) if v["n"].as_i64() == Some(n) && v["type"].is_string() => json!({
            "n": n, "sequence": n, "seg": seg, "global_seq": null,
            "type": v["type"], "occurred_at": v["occurred_at"], "payload": v["payload"],
        }),
        _ => json!({
            "n": n, "sequence": n, "seg": seg, "global_seq": null, "type": crate::session_output::LINE,
            "occurred_at": null,
            "payload": {"stream": "stdout", "line": String::from_utf8_lossy(line), "cut": true},
        }),
    }
}

/// The last `n` of the segments (0: none).
pub fn last_n(segs: &[Seg]) -> i64 {
    segs.iter()
        .rev()
        .find(|s| s.last >= s.meta.first)
        .map_or(0, |s| s.last)
}

/// The first `n` of the segments (`None`: none).
pub fn first_n(segs: &[Seg]) -> Option<i64> {
    segs.iter()
        .find(|s| s.last >= s.meta.first)
        .map(|s| s.meta.first)
}

/// A session's segment folder, when its id may name one.
pub fn session_dir(store: &Store, session_id: &str) -> Option<PathBuf> {
    id_ok(session_id).then(|| root(store).join(session_id))
}

/// The stdout and stderr lines (their `line` text) among a session's last `count` records, oldest
/// first (`None`: the session has no segments; its lines are in the events).
pub fn tail_lines(store: &Store, session_id: &str, count: usize) -> Option<Vec<String>> {
    let dir = session_dir(store, session_id)?;
    let told = told(store, session_id).ok()??;
    let segs = segments(&dir, &told, false);
    let hi = last_n(&segs);
    let lo = (hi - i64::try_from(count).unwrap_or(i64::MAX) + 1).max(1);
    Some(
        records(&dir, &segs, lo, hi)
            .into_iter()
            .filter(|v| v["type"] == crate::session_output::LINE)
            .filter_map(|v| v["payload"]["line"].as_str().map(str::to_owned))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn a_store() -> (tempfile::TempDir, Arc<Store>) {
        let d = tempfile::tempdir().unwrap();
        let s = Arc::new(Store::open(&d.path().join("db.sqlite")).unwrap());
        (d, s)
    }

    const SID: &str = "s_0123456789abcdef";

    fn writer(store: &Arc<Store>, free: Arc<AtomicU64>) -> Writer {
        let dir = root(store).join(SID);
        Writer::with_free(
            store.clone(),
            SID,
            dir,
            Box::new(move |_: &Path| Some(free.load(Ordering::SeqCst))),
        )
    }

    fn line(w: &mut Writer, t: &str) -> Option<i64> {
        w.append(
            crate::session_output::LINE,
            json!({"stream": "stdout", "line": t, "cut": false}),
        )
    }

    /// b58db 12-15: what goes beside a record is written before the record, so a reader that
    /// sees the record finds it; told the `n` the record then has.
    #[test]
    fn what_goes_beside_a_record_is_there_before_the_record() {
        let (_d, store) = a_store();
        let mut w = writer(&store, plenty());
        assert_eq!(line(&mut w, "one"), Some(1));
        let mut told = None;
        let n = w.append_then(
            crate::session_output::LINE,
            json!({"stream": "stdout", "line": "two", "cut": false}),
            |n| {
                let (_, recs) = read_all(&store, true);
                told = Some((n, texts(&recs)));
            },
        );
        assert_eq!(n, Some(2));
        let (at, seen) = told.expect("reason: not_told");
        assert_eq!(at, 2, "reason: told_another_n");
        // texts() says each as "<n> <line>" (001c4 r40t4)
        assert_eq!(seen, vec!["1 one"], "reason: told_after_the_record");
        let (_, recs) = read_all(&store, true);
        assert_eq!(texts(&recs), vec!["1 one", "2 two"]);
    }

    fn plenty() -> Arc<AtomicU64> {
        Arc::new(AtomicU64::new(100 * 1024 * 1024 * 1024))
    }

    fn read_all(store: &Store, live: bool) -> (Vec<Seg>, Vec<Value>) {
        let dir = session_dir(store, SID).unwrap();
        let told = told(store, SID).unwrap().unwrap();
        let segs = segments(&dir, &told, live);
        let hi = last_n(&segs);
        let recs = records(&dir, &segs, 1, hi);
        (segs, recs)
    }

    fn texts(recs: &[Value]) -> Vec<String> {
        recs.iter()
            .map(|v| {
                format!(
                    "{} {}",
                    v["n"],
                    v["payload"]["line"].as_str().unwrap_or("-")
                )
            })
            .collect()
    }

    /// Lines get `n` from 1 without a gap, and read back the same, with the segment closed and
    /// its sha the bytes' own.
    #[test]
    fn lines_are_numbered_from_one_and_read_back() {
        let (_d, store) = a_store();
        let mut w = writer(&store, plenty());
        assert_eq!(line(&mut w, "a"), Some(1), "reason: not_from_one");
        assert_eq!(line(&mut w, "b"), Some(2), "reason: number_skipped");
        assert_eq!(line(&mut w, "c"), Some(3), "reason: number_skipped");
        w.close();
        let (segs, recs) = read_all(&store, false);
        assert_eq!(texts(&recs), vec!["1 a", "2 b", "3 c"], "reason: read_back");
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].state, State::Closed, "reason: closed_and_same");
        assert_eq!(recs[1]["sequence"], 2);
        assert_eq!(recs[1]["type"], "session.output");
    }

    /// A session whose first segment comes while its events are read is read from its segments,
    /// its line not lost (a quick program's output came back with its end and no line); one with
    /// no segment is read from its events.
    #[test]
    fn a_segment_that_comes_while_the_events_are_read_is_read() {
        let (_d, store) = a_store();
        let none = kept(&store, SID, || Ok(7)).unwrap();
        assert!(matches!(none, Kept::Events(7)), "reason: events_not_given");
        let mut w = writer(&store, plenty());
        let got = kept(&store, SID, || {
            line(&mut w, "a");
            w.close();
            Ok(())
        })
        .unwrap();
        let Kept::Segments(dir, told) = got else {
            panic!("reason: line_lost");
        };
        let segs = segments(&dir, &told, true);
        let recs = records(&dir, &segs, 1, last_n(&segs));
        assert_eq!(texts(&recs), vec!["1 a"], "reason: line_lost");
        let again = kept(&store, SID, || -> aib_store::Result<()> {
            panic!("reason: events_read_for_nothing")
        });
        assert!(matches!(again, Ok(Kept::Segments(..))));
    }

    /// A segment that would pass its size ends, and the next starts with the next `n`: no line
    /// lost or given twice across the cut.
    #[test]
    fn a_full_segment_goes_on_in_the_next_with_no_gap() {
        let (_d, store) = a_store();
        let mut w = writer(&store, plenty());
        let big = "x".repeat(1024 * 1024);
        for i in 0..20 {
            assert_eq!(
                line(&mut w, &format!("{i}{big}")),
                Some(i + 1),
                "reason: number_skipped"
            );
        }
        w.close();
        let (segs, recs) = read_all(&store, false);
        assert!(segs.len() >= 2, "reason: no_second_segment");
        for p in segs.windows(2) {
            assert_eq!(
                p[1].meta.first,
                p[0].last + 1,
                "reason: gap_between_segments"
            );
        }
        let ns: Vec<i64> = recs.iter().map(|v| v["n"].as_i64().unwrap()).collect();
        assert_eq!(ns, (1..=20).collect::<Vec<_>>(), "reason: lost_or_twice");
        assert!(
            segs.iter().all(|s| s.state == State::Closed),
            "reason: segment_not_closed"
        );
        assert!(recs[19]["payload"]["line"]
            .as_str()
            .unwrap()
            .starts_with("19x"));
    }

    /// A closed segment changed on disk reads as `changed`, its records still given.
    #[test]
    fn a_changed_segment_is_said_and_still_read() {
        let (_d, store) = a_store();
        let mut w = writer(&store, plenty());
        line(&mut w, "alpha");
        line(&mut w, "beta");
        w.close();
        // read (and checked) once before it is changed: the check is not kept past the change
        let (segs, _) = read_all(&store, false);
        assert_eq!(segs[0].state, State::Closed);
        let p = session_dir(&store, SID).unwrap().join(seg_name(1));
        let was = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, was.replace("alpha", "ALPHA")).unwrap();
        let (segs, recs) = read_all(&store, false);
        assert_eq!(segs[0].state, State::Changed, "reason: sha_not_checked");
        assert_eq!(texts(&recs), vec!["1 ALPHA", "2 beta"]);
    }

    /// A segment never closed by a session that is not running is `cut`: its whole lines read,
    /// the half line at its end does not; a running session's is `open`.
    #[test]
    fn an_unclosed_segment_is_cut_and_its_half_line_dropped() {
        let (_d, store) = a_store();
        let mut w = writer(&store, plenty());
        line(&mut w, "one");
        line(&mut w, "two");
        // aibd killed: no close; half a record at the end
        let p = session_dir(&store, SID).unwrap().join(seg_name(1));
        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all(b"{\"n\":3,\"type\":\"session.ou").unwrap();
        drop(w);
        let (segs, recs) = read_all(&store, false);
        assert_eq!(segs[0].state, State::Cut, "reason: not_cut");
        assert_eq!(
            texts(&recs),
            vec!["1 one", "2 two"],
            "reason: half_line_read"
        );
        let (segs, _) = read_all(&store, true);
        assert_eq!(segs[0].state, State::Open, "reason: live_not_open");
    }

    /// Below 10 GiB free nothing is stored and it is said once; at 12 GiB storing starts again,
    /// said once, and the numbers go on without a gap.
    #[test]
    fn a_nearly_full_disk_pauses_and_resumes_storing() {
        let (_d, store) = a_store();
        let free = plenty();
        let mut w = writer(&store, free.clone());
        assert_eq!(line(&mut w, "before"), Some(1));
        free.store(9 * 1024 * 1024 * 1024, Ordering::SeqCst);
        w.checked = None;
        assert_eq!(line(&mut w, "dropped"), None, "reason: stored_when_full");
        w.checked = None;
        assert_eq!(line(&mut w, "dropped2"), None);
        free.store(11 * 1024 * 1024 * 1024, Ordering::SeqCst);
        w.checked = None;
        assert_eq!(line(&mut w, "still"), None, "reason: resumed_below_bound");
        free.store(13 * 1024 * 1024 * 1024, Ordering::SeqCst);
        w.checked = None;
        assert_eq!(line(&mut w, "after"), Some(2), "reason: not_resumed");
        w.close();
        let told = told(&store, SID).unwrap().unwrap();
        assert_eq!(told.store, Some((false, 13)));
        let kinds: Vec<String> = store
            .events_of(&aggregate_id(SID), 0, 100)
            .unwrap()
            .iter()
            .map(|e| e.event_type.clone())
            .collect();
        assert_eq!(
            kinds.iter().filter(|k| *k == PAUSED).count(),
            1,
            "reason: paused_said"
        );
        assert_eq!(kinds.iter().filter(|k| *k == RESUMED).count(), 1);
        let (segs, recs) = read_all(&store, false);
        assert_eq!(texts(&recs), vec!["1 before", "2 after"]);
        assert_eq!(segs.len(), 2, "reason: pause_closes_the_segment");
    }

    /// The folder is 0700, the file 0600, and a link where the folder goes is not followed.
    #[cfg(unix)]
    #[test]
    fn files_are_owner_only_and_a_link_is_not_followed() {
        use std::os::unix::fs::PermissionsExt;
        let (d, store) = a_store();
        let mut w = writer(&store, plenty());
        line(&mut w, "x");
        let dir = session_dir(&store, SID).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700, "reason: dir_mode");
        assert_eq!(mode(&dir.join(seg_name(1))), 0o600, "reason: file_mode");
        // another session whose folder is a link to somewhere else
        let elsewhere = d.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        let other = "s_fedcba9876543210";
        std::os::unix::fs::symlink(&elsewhere, root(&store).join(other)).unwrap();
        let mut w2 = Writer::with_free(
            store.clone(),
            other,
            root(&store).join(other),
            Box::new(|_: &Path| Some(100 * 1024 * 1024 * 1024)),
        );
        assert_eq!(line(&mut w2, "y"), None, "reason: through_link");
        assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    }

    /// A segment's line table is read on from where it stopped as the file grows.
    #[test]
    fn an_open_segment_reads_on_as_it_grows() {
        let (_d, store) = a_store();
        let mut w = writer(&store, plenty());
        line(&mut w, "a");
        let (_, recs) = read_all(&store, true);
        assert_eq!(texts(&recs), vec!["1 a"]);
        line(&mut w, "b");
        line(&mut w, "c");
        let (segs, recs) = read_all(&store, true);
        assert_eq!(
            texts(&recs),
            vec!["1 a", "2 b", "3 c"],
            "reason: growth_not_read"
        );
        assert_eq!(segs[0].state, State::Open);
        let dir = session_dir(&store, SID).unwrap();
        assert_eq!(texts(&records(&dir, &segs, 2, 2)), vec!["2 b"]);
    }

    #[test]
    fn only_a_plain_session_id_names_a_folder() {
        assert!(id_ok(SID));
        for bad in ["", "..", "a/b", "a\\b", "s_x.y", &"a".repeat(65)] {
            assert!(!id_ok(bad), "reason: bad_id_taken {bad}");
        }
        assert!(name_ok("seg-000001.jsonl"));
        for bad in ["seg-1.jsonl", "../seg-000001.jsonl", "seg-00000a.jsonl"] {
            assert!(!name_ok(bad), "reason: bad_name_taken {bad}");
        }
    }
}
