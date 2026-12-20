//! SQLite storage for aibd (ADR 0002): rusqlite with the bundled SQLite, one
//! writer thread, read connections opened per call, migrations embedded from
//! `/migrations`.
//!
//! The API is synchronous on purpose; async callers use `spawn_blocking`.

pub mod alarms;
mod alive;
pub mod brain_library;
pub mod brain_notes;
pub mod flow;
mod idem;
pub mod managed_test;
mod messages;
mod migrate;
pub mod nav_folders;
pub mod net_allow;
pub mod perm_raise;
pub mod perm_templates;
pub mod ranks;
pub mod registry_archive;
mod seat_meta;
pub mod seat_moves;
pub mod seat_perm;
mod seats;
mod sessions;
mod threads;
mod workspace;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::JoinHandle;

pub use alarms::{Alarm, ALARMS_MAX, ALARM_KINDS, ALARM_TIMES};
pub use alive::{AliveDown, AliveRow, ALIVE_MIN_AFTER_S};
pub use brain_notes::{BrainNote, NotesOf, NOTES_LIST_MAX};
pub use idem::{IdemClaim, IN_PROGRESS};
pub use messages::writes_done as message_writes_done;
pub use messages::{
    Inserted, MessageDb, MessageFact, MessageRow, UnreadRow, Updated, BODY_KEEP_DAYS, IMPORTED_MAX,
    MESSAGES_FILE, MESSAGES_SCHEMA, PAGE_MAX, PERSON_WORDS,
};
pub use migrate::{Migration, MIGRATIONS};
pub use nav_folders::{Exists, NavChange, NavFolder, NavItem, NavTree, NavWrite, Place};
pub use perm_raise::{PermLower, PermRaise, RAISE_STATES};
pub use perm_templates::{PermTemplate, PermTemplateLog, TplWrite};
pub use registry_archive::{ArchivedItem, MergeBatch, MergeStep, SeatNext};
pub use seat_meta::{BrandRow, ResumeFill, SeatMeta};
pub use seat_perm::{PermState, PermWrite, SeatPerm, SeatPermLog, SEAT_PERM_LOG_MAX};
pub use seats::{IdemKey, Seat, SeatArchive, SeatCreate, ARCHIVED};
pub use sessions::{seat_sessions_running_at, SessionRow, ENDED_BY_RESTART};
pub use threads::{Member, Opened, Reaction, ThreadHit, ThreadRow, CATEGORIES, SEARCH_MAX};
pub use workspace::{
    Added, AssignRow, NodeRow, NodeSet, WorkspaceDb, ASSIGN_PER_NODE_MAX, WORKSPACE_FILE,
    WORKSPACE_SCHEMA,
};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("migration {version} ({name}) was changed after it was applied")]
    MigrationChecksum { version: i64, name: String },
    #[error("database has migration {0} that this build does not know (newer aibd?)")]
    UnknownMigration(i64),
    #[error("writer thread is gone")]
    WriterGone,
    #[error("invalid write: {0}")]
    Invalid(&'static str),
    #[error("aggregate {aggregate_id}: expected next sequence {expected}, got {got}")]
    SequenceConflict {
        aggregate_id: String,
        expected: i64,
        got: i64,
    },
}

/// [`Store::events_of_seat_since`]'s read, from a place in the order of writing.
const EVENTS_OF_SEAT_SQL: &str = "SELECT global_seq, event_id, aggregate_type, aggregate_id,
        sequence, type, schema_version, correlation_id, occurred_at, payload
     FROM events
     WHERE global_seq >= ?1 AND type = ?2
       AND CASE WHEN json_valid(payload) THEN json_extract(payload, '$.seat_id') = ?3
             AND json_type(payload, '$.kind') IS NOT 'null' END
     ORDER BY global_seq LIMIT ?4";

pub type Result<T> = std::result::Result<T, StoreError>;

impl StoreError {
    /// An insert met an `event_id` already in `events` (its UNIQUE): the event is there
    /// (AI Dev Flow's fixed ids, FLOW 1.1 做法 r2 第 3 節). Any other failure, a
    /// [`StoreError::SequenceConflict`] among them, is not.
    pub fn is_event_id_taken(&self) -> bool {
        matches!(
            self,
            StoreError::Sqlite(rusqlite::Error::SqliteFailure(e, Some(msg)))
                if e.code == rusqlite::ErrorCode::ConstraintViolation
                    && msg.contains("events.event_id")
        )
    }
}

/// An event to append. `sequence` must be the next one for the aggregate
/// (optimistic concurrency, like 1.x `--if-rev`).
#[derive(Debug, Clone)]
pub struct NewEvent {
    pub event_id: String,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub sequence: i64,
    pub event_type: String,
    pub correlation_id: Option<String>,
    pub occurred_at: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredEvent {
    pub global_seq: i64,
    pub event_id: String,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub sequence: i64,
    pub event_type: String,
    pub schema_version: i64,
    pub correlation_id: Option<String>,
    pub occurred_at: String,
    pub payload: serde_json::Value,
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// Called after every write that succeeded (S89-events-push: aibd wakes its event streams).
type AfterWrite = Box<dyn Fn() + Send + Sync>;

pub struct Store {
    path: PathBuf,
    tx: Option<mpsc::Sender<Job>>,
    writer: Option<JoinHandle<()>>,
    after_write: std::sync::OnceLock<AfterWrite>,
}

fn configure(conn: &Connection) -> Result<()> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(())
}

impl Store {
    /// Open (or create) the database, apply pending migrations, start the writer.
    pub fn open(path: &Path) -> Result<Store> {
        let mut conn = Connection::open(path)?;
        configure(&conn)?;
        migrate::apply(&mut conn, MIGRATIONS)?;
        let (tx, rx) = mpsc::channel::<Job>();
        let writer = std::thread::Builder::new()
            .name("aib-store-writer".into())
            .spawn(move || {
                for job in rx {
                    job(&mut conn);
                }
            })
            .map_err(|_| StoreError::WriterGone)?;
        Ok(Store {
            path: path.to_path_buf(),
            tx: Some(tx),
            writer: Some(writer),
            after_write: std::sync::OnceLock::new(),
        })
    }

    fn write<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (rtx, rrx) = mpsc::sync_channel(1);
        let job: Job = Box::new(move |c| {
            let _ = rtx.send(f(c));
        });
        self.tx
            .as_ref()
            .ok_or(StoreError::WriterGone)?
            .send(job)
            .map_err(|_| StoreError::WriterGone)?;
        let out = rrx.recv().map_err(|_| StoreError::WriterGone)?;
        if out.is_ok() {
            if let Some(f) = self.after_write.get() {
                f();
            }
        }
        out
    }

    /// S89-events-push: `f` runs after every write that succeeded, on the caller's thread
    /// (keep it cheap: aibd bumps a counter). Set once; a second call is ignored.
    pub fn on_write(&self, f: impl Fn() + Send + Sync + 'static) {
        let _ = self.after_write.set(Box::new(f));
    }

    fn read(&self) -> Result<Connection> {
        let c = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(c)
    }

    /// Append events in one transaction; returns their `global_seq` values.
    /// Fails without writing anything if any sequence is not the next one.
    pub fn append(&self, events: Vec<NewEvent>) -> Result<Vec<i64>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            let mut out = Vec::with_capacity(events.len());
            for e in &events {
                out.push(insert_event(&tx, e)?);
            }
            tx.commit()?;
            Ok(out)
        })
    }

    /// Append one event as the next of its aggregate: its `sequence` is read in the same
    /// transaction (the one given is not used). FLOW 1.2 做法 r3 §3 (18992 L1): AI Dev Flow's
    /// events take their sequence from this database, never from its own file.
    pub fn append_next(&self, mut event: NewEvent) -> Result<i64> {
        self.write(move |c| {
            let tx = c.transaction()?;
            let last: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sequence), 0) FROM events WHERE aggregate_id = ?1",
                params![event.aggregate_id],
                |r| r.get(0),
            )?;
            event.sequence = last + 1;
            let seq = insert_event(&tx, &event)?;
            tx.commit()?;
            Ok(seq)
        })
    }

    /// Events with `global_seq > cursor`, oldest first, at most `limit`.
    pub fn events_after(&self, cursor: i64, limit: u32) -> Result<Vec<StoredEvent>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT global_seq, event_id, aggregate_type, aggregate_id, sequence, type,
                    schema_version, correlation_id, occurred_at, payload
             FROM events WHERE global_seq > ?1 ORDER BY global_seq LIMIT ?2",
        )?;
        let rows = st.query_map(params![cursor, limit], |r| {
            let payload: String = r.get(9)?;
            Ok(StoredEvent {
                global_seq: r.get(0)?,
                event_id: r.get(1)?,
                aggregate_type: r.get(2)?,
                aggregate_id: r.get(3)?,
                sequence: r.get(4)?,
                event_type: r.get(5)?,
                schema_version: r.get(6)?,
                correlation_id: r.get(7)?,
                occurred_at: r.get(8)?,
                payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The newest `global_seq` (0 when there is none): one read of the key's end.
    pub fn latest_seq(&self) -> Result<i64> {
        let c = self.read()?;
        Ok(
            c.query_row("SELECT COALESCE(MAX(global_seq), 0) FROM events", [], |r| {
                r.get(0)
            })?,
        )
    }

    /// b58db R1 (DESIGN-page-perf-backend): the events with `cursor < global_seq <= upto`, of
    /// `aggregate_id` and of `types` when given, oldest first, at most `limit`: the first ones,
    /// or with `tail` the last ones. `type` is not indexed: a filtered read scans (the page asks
    /// once at a reload).
    pub fn events_where(
        &self,
        cursor: i64,
        upto: i64,
        limit: u32,
        aggregate_id: Option<&str>,
        types: Option<&[String]>,
        tail: bool,
    ) -> Result<Vec<StoredEvent>> {
        let c = self.read()?;
        let list = types.map(|t| serde_json::to_string(t).unwrap_or_else(|_| "[]".into()));
        let order = if tail { "DESC" } else { "ASC" };
        let mut st = c.prepare(&format!(
            "SELECT global_seq, event_id, aggregate_type, aggregate_id, sequence, type,
                    schema_version, correlation_id, occurred_at, payload
             FROM (SELECT * FROM events WHERE global_seq > ?1 AND global_seq <= ?2
                   AND (?3 IS NULL OR aggregate_id = ?3)
                   AND (?4 IS NULL OR type IN (SELECT value FROM json_each(?4)))
                   ORDER BY global_seq {order} LIMIT ?5)
             ORDER BY global_seq"
        ))?;
        let rows = st.query_map(params![cursor, upto, aggregate_id, list, limit], |r| {
            let payload: String = r.get(9)?;
            Ok(StoredEvent {
                global_seq: r.get(0)?,
                event_id: r.get(1)?,
                aggregate_type: r.get(2)?,
                aggregate_id: r.get(3)?,
                sequence: r.get(4)?,
                event_type: r.get(5)?,
                schema_version: r.get(6)?,
                correlation_id: r.get(7)?,
                occurred_at: r.get(8)?,
                payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The last `limit` events of the given types, oldest first (N-ws-dismiss-persist: the
    /// slots' dismissals replayed at start). No index on `type`: one scan, at start only.
    pub fn events_of_types(&self, types: &[&str], limit: u32) -> Result<Vec<StoredEvent>> {
        let c = self.read()?;
        let list = serde_json::to_string(types).unwrap_or_else(|_| "[]".into());
        let mut st = c.prepare(
            "SELECT global_seq, event_id, aggregate_type, aggregate_id, sequence, type,
                    schema_version, correlation_id, occurred_at, payload
             FROM (SELECT * FROM events WHERE type IN (SELECT value FROM json_each(?1))
                   ORDER BY global_seq DESC LIMIT ?2)
             ORDER BY global_seq",
        )?;
        let rows = st.query_map(params![list, limit], |r| {
            let payload: String = r.get(9)?;
            Ok(StoredEvent {
                global_seq: r.get(0)?,
                event_id: r.get(1)?,
                aggregate_type: r.get(2)?,
                aggregate_id: r.get(3)?,
                sequence: r.get(4)?,
                event_type: r.get(5)?,
                schema_version: r.get(6)?,
                correlation_id: r.get(7)?,
                occurred_at: r.get(8)?,
                payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The events of type `event_type` whose payload names the seat `seat`, from a minute before
    /// `since` (RFC 3339) on, oldest first, at most `limit` (2.1.5: a test run among a task's). One
    /// whose `kind` says it is nothing looked for (null: a command that runs no test) is passed
    /// over and not counted to the limit; one from before there was a `kind` is given.
    /// Neither type, seat nor time is indexed, and `global_seq` goes with time but for clocks
    /// and writers out of step (the minute): the place to begin is found by halving, and only
    /// what is after it is looked through (18992 r3 L4).
    pub fn events_of_seat_since(
        &self,
        event_type: &str,
        seat: &str,
        since: &str,
        limit: u32,
    ) -> Result<Vec<StoredEvent>> {
        let c = self.read()?;
        let from: Option<String> = c.query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?1, '-60 seconds')",
            [since],
            |r| r.get(0),
        )?;
        let from = from.ok_or(rusqlite::Error::InvalidQuery)?;
        let (mut low, mut high): (i64, i64) = c.query_row(
            "SELECT COALESCE(MIN(global_seq), 0), COALESCE(MAX(global_seq), 0) FROM events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        // the first event not before `from` is in low..=high + 1
        high += 1;
        let mut at = c.prepare(
            "SELECT occurred_at FROM events WHERE global_seq >= ?1 ORDER BY global_seq LIMIT 1",
        )?;
        while low < high {
            let mid = low + (high - low) / 2;
            let when: Option<String> = at.query_row([mid], |r| r.get(0)).optional()?;
            if when.is_some_and(|w| w < from) {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        let mut st = c.prepare(EVENTS_OF_SEAT_SQL)?;
        let rows = st.query_map(params![low, event_type, seat, limit], |r| {
            let payload: String = r.get(9)?;
            Ok(StoredEvent {
                global_seq: r.get(0)?,
                event_id: r.get(1)?,
                aggregate_type: r.get(2)?,
                aggregate_id: r.get(3)?,
                sequence: r.get(4)?,
                event_type: r.get(5)?,
                schema_version: r.get(6)?,
                correlation_id: r.get(7)?,
                occurred_at: r.get(8)?,
                payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The last `limit` events, oldest first (N-workspace slots: the newest few, not from a
    /// cursor).
    pub fn events_last(&self, limit: u32) -> Result<Vec<StoredEvent>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT global_seq, event_id, aggregate_type, aggregate_id, sequence, type,
                    schema_version, correlation_id, occurred_at, payload
             FROM (SELECT * FROM events ORDER BY global_seq DESC LIMIT ?1)
             ORDER BY global_seq",
        )?;
        let rows = st.query_map(params![limit], |r| {
            let payload: String = r.get(9)?;
            Ok(StoredEvent {
                global_seq: r.get(0)?,
                event_id: r.get(1)?,
                aggregate_type: r.get(2)?,
                aggregate_id: r.get(3)?,
                sequence: r.get(4)?,
                event_type: r.get(5)?,
                schema_version: r.get(6)?,
                correlation_id: r.get(7)?,
                occurred_at: r.get(8)?,
                payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// An aggregate's events after a global cursor, retaining global ordering.
    pub fn events_for_after(
        &self,
        aggregate_id: &str,
        cursor: i64,
        limit: u32,
    ) -> Result<Vec<StoredEvent>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT global_seq, event_id, aggregate_type, aggregate_id, sequence, type,
                    schema_version, correlation_id, occurred_at, payload
             FROM events WHERE aggregate_id = ?1 AND global_seq > ?2 ORDER BY global_seq LIMIT ?3",
        )?;
        let rows = st.query_map(params![aggregate_id, cursor, limit], |r| {
            let payload: String = r.get(9)?;
            Ok(StoredEvent {
                global_seq: r.get(0)?,
                event_id: r.get(1)?,
                aggregate_type: r.get(2)?,
                aggregate_id: r.get(3)?,
                sequence: r.get(4)?,
                event_type: r.get(5)?,
                schema_version: r.get(6)?,
                correlation_id: r.get(7)?,
                occurred_at: r.get(8)?,
                payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// One aggregate's events with `sequence > after`, in order, at most `limit`.
    pub fn events_of(
        &self,
        aggregate_id: &str,
        after: i64,
        limit: u32,
    ) -> Result<Vec<StoredEvent>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT global_seq, event_id, aggregate_type, aggregate_id, sequence, type,
                    schema_version, correlation_id, occurred_at, payload
             FROM events WHERE aggregate_id = ?1 AND sequence > ?2 ORDER BY sequence LIMIT ?3",
        )?;
        let rows = st.query_map(params![aggregate_id, after, limit], |r| {
            let payload: String = r.get(9)?;
            Ok(StoredEvent {
                global_seq: r.get(0)?,
                event_id: r.get(1)?,
                aggregate_type: r.get(2)?,
                aggregate_id: r.get(3)?,
                sequence: r.get(4)?,
                event_type: r.get(5)?,
                schema_version: r.get(6)?,
                correlation_id: r.get(7)?,
                occurred_at: r.get(8)?,
                payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Whether an event with this `event_id` is in `events` (AI Dev Flow looks before it
    /// writes a row's event again at start).
    pub fn has_event(&self, event_id: &str) -> Result<bool> {
        let c = self.read()?;
        let n: i64 = c.query_row(
            "SELECT COUNT(*) FROM events WHERE event_id = ?1",
            params![event_id],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// One aggregate's events with `sequence < before`, the last `limit` of them, in order
    /// (seat output read backwards, 001c4 12-11 segments: an old session reads the same way).
    pub fn events_of_before(
        &self,
        aggregate_id: &str,
        before: i64,
        limit: u32,
    ) -> Result<Vec<StoredEvent>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT global_seq, event_id, aggregate_type, aggregate_id, sequence, type,
                    schema_version, correlation_id, occurred_at, payload
             FROM (SELECT * FROM events WHERE aggregate_id = ?1 AND sequence < ?2
                   ORDER BY sequence DESC LIMIT ?3)
             ORDER BY sequence",
        )?;
        let rows = st.query_map(params![aggregate_id, before, limit], |r| {
            let payload: String = r.get(9)?;
            Ok(StoredEvent {
                global_seq: r.get(0)?,
                event_id: r.get(1)?,
                aggregate_type: r.get(2)?,
                aggregate_id: r.get(3)?,
                sequence: r.get(4)?,
                event_type: r.get(5)?,
                schema_version: r.get(6)?,
                correlation_id: r.get(7)?,
                occurred_at: r.get(8)?,
                payload: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Null),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The database file this store was opened on (aibd keeps seat output segments beside it).
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Versions recorded in `schema_migrations`, ascending.
    pub fn applied_migrations(&self) -> Result<Vec<i64>> {
        let c = self.read()?;
        let mut st = c.prepare("SELECT version FROM schema_migrations ORDER BY version")?;
        let v = st.query_map([], |r| r.get(0))?;
        Ok(v.collect::<std::result::Result<_, _>>()?)
    }

    /// `PRAGMA integrity_check` (spec 16: run at start and after updates).
    pub fn integrity_ok(&self) -> Result<bool> {
        let c = self.read()?;
        let r: Option<String> = c
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .optional()?;
        Ok(r.as_deref() == Some("ok"))
    }
}

/// Insert one event inside an open transaction; its `sequence` must be the
/// next one for the aggregate. Returns its `global_seq`.
fn insert_event(tx: &rusqlite::Transaction<'_>, e: &NewEvent) -> Result<i64> {
    let last: i64 = tx.query_row(
        "SELECT COALESCE(MAX(sequence), 0) FROM events WHERE aggregate_id = ?1",
        params![e.aggregate_id],
        |r| r.get(0),
    )?;
    if e.sequence != last + 1 {
        return Err(StoreError::SequenceConflict {
            aggregate_id: e.aggregate_id.clone(),
            expected: last + 1,
            got: e.sequence,
        });
    }
    tx.execute(
        "INSERT INTO events (event_id, aggregate_type, aggregate_id, sequence, type,
             correlation_id, occurred_at, payload)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            e.event_id,
            e.aggregate_type,
            e.aggregate_id,
            e.sequence,
            e.event_type,
            e.correlation_id,
            e.occurred_at,
            e.payload.to_string(),
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

impl Drop for Store {
    fn drop(&mut self) {
        drop(self.tx.take());
        if let Some(h) = self.writer.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// 18992 r3 L4: the read begins at its place in the order of writing, never at the first.
    #[test]
    fn a_seats_events_are_searched_for_from_a_place_not_from_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("aibd.sqlite")).unwrap();
        let c = s.read().unwrap();
        let plan = format!("EXPLAIN QUERY PLAN {EVENTS_OF_SEAT_SQL}");
        let mut st = c.prepare(&plan).unwrap();
        let steps: Vec<String> = st
            .query_map(params![1, "t", "a", 9], |r| r.get(3))
            .unwrap()
            .map(std::result::Result::unwrap)
            .collect();
        let all = steps.join("; ");
        assert!(all.contains("SEARCH events"), "reason: scanned {all}");
        assert!(!all.contains("SCAN") && !all.contains("TEMP"), "{all}");
    }
}
