//! AI Dev Flow's own database file, `<data>/dev-flow.sqlite` (FLOW 1.1 做法 r2; 18992 r1/r2,
//! aeb5c r1): projects, tickets, step moves, time spans and the requests already answered.
//!
//! Why its own file: the same reason as the message library. A migration in the main database
//! makes an older aibd refuse to start after a downgrade (`UnknownMigration`); this file has its
//! own `user_version`, and an older aibd never opens it.
//!
//! **Opening never makes a file it should not.** Unlike [`crate::MessageDb::open`] (which creates
//! a missing file and lays tables over a 0-byte one), [`FlowDb::open`]:
//! - with no file, builds it under a temporary name of its own, closes it, and only then links
//!   it to the real name (`hard_link`, which refuses a name that exists; `rename` would replace
//!   it on Unix and Windows alike). The temporary file is the only one it ever deletes;
//! - with a file, reads it read-only first: 0 bytes, `user_version` 0, a failing `quick_check`
//!   or a newer version is refused and left exactly as it is, with the reason. The version is
//!   read with `PRAGMA user_version`, never from the file header (the header can say 0 while the
//!   real value is still in `-wal`; aeb5c 12-11, SQLite 3.54.1).
//!
//! **Append-only tables** (tickets, steps, requests; spans once they end): triggers refuse
//! UPDATE and DELETE, written out column by column with `IS` (so a NULL column changing is seen
//! too). The only update allowed is `journaled` 0 → 1 with every other column the same. A third
//! trigger refuses an INSERT over an existing key: `INSERT OR REPLACE` deletes the old row
//! without firing DELETE triggers while `recursive_triggers` is off (SQLite's default); the
//! writer turns `recursive_triggers` on as well (aeb5c L1), and the INSERT trigger holds for any
//! other connection. These triggers guard against **our own code** writing wrong; a program of
//! the same user can change the file, and nothing here says otherwise (R24).
//!
//! **Events**: a row is written with `journaled = 0`; aibd writes its event to the main
//! database (`event_id` = [`event_id`], fixed) and then marks it. At the next start aibd looks
//! for each [`FlowDb::unjournaled`] row's event in `events` first and only writes it when it is
//! not there (18992 L1: one check, no second layer).
//!
//! Same shape as [`crate::MessageDb`]: one writer thread, read connections per call.

use crate::{Result, StoreError};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row, Transaction};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

/// `PRAGMA user_version` this build writes and reads.
pub const FLOW_SCHEMA: i64 = 1;
/// The file name under the data directory.
pub const FLOW_FILE: &str = "dev-flow.sqlite";

const TABLES_V1: &str = "
CREATE TABLE projects (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    station      TEXT NOT NULL,
    budget_milli INTEGER,
    ruleset      TEXT NOT NULL,
    rev          INTEGER NOT NULL,
    tree_rev     INTEGER NOT NULL,
    created_at   TEXT NOT NULL,
    journaled    INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE items (
    id          TEXT PRIMARY KEY,
    project     TEXT NOT NULL,
    parent      TEXT,
    level       INTEGER NOT NULL,
    ord         INTEGER NOT NULL,
    name        TEXT NOT NULL,
    how_to_test TEXT NOT NULL,
    est_min     INTEGER,
    skip_at     TEXT,
    skip_why    TEXT,
    ruleset     TEXT,
    extra_rules TEXT,
    rev         INTEGER NOT NULL,
    journaled   INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE tickets (
    id        TEXT PRIMARY KEY,
    project   TEXT NOT NULL,
    item      TEXT NOT NULL,
    kind      TEXT NOT NULL,
    who       TEXT NOT NULL,
    body      TEXT NOT NULL,
    at        TEXT NOT NULL,
    journaled INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE steps (
    id              TEXT PRIMARY KEY,
    item            TEXT NOT NULL,
    from_cell       TEXT NOT NULL,
    to_cell         TEXT NOT NULL,
    ruleset         TEXT NOT NULL,
    ruleset_version INTEGER NOT NULL,
    ticket          TEXT,
    prompt          TEXT NOT NULL,
    at              TEXT NOT NULL,
    journaled       INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE requests (
    who      TEXT NOT NULL,
    req_key  TEXT NOT NULL,
    body_sha TEXT NOT NULL,
    answer   TEXT NOT NULL,
    at       TEXT NOT NULL,
    PRIMARY KEY (who, req_key)
);
CREATE TABLE spans (
    id         TEXT PRIMARY KEY,
    run        TEXT NOT NULL,
    cell       TEXT NOT NULL,
    who        TEXT NOT NULL,
    kind       TEXT NOT NULL,
    start_at   TEXT NOT NULL,
    last_alive TEXT NOT NULL,
    end_at     TEXT,
    ms         INTEGER,
    estimated  INTEGER NOT NULL DEFAULT 0,
    result     TEXT
);
CREATE UNIQUE INDEX spans_one_open ON spans (who) WHERE end_at IS NULL;
";

/// An append-only table: its columns in table order (a test holds them to `PRAGMA table_info`)
/// and the condition naming an existing row with the new row's key.
pub(crate) struct AppendOnly {
    pub(crate) table: &'static str,
    pub(crate) cols: &'static [&'static str],
    key: &'static str,
}

const TICKET_COLS: &[&str] = &[
    "id",
    "project",
    "item",
    "kind",
    "who",
    "body",
    "at",
    "journaled",
];
const STEP_COLS: &[&str] = &[
    "id",
    "item",
    "from_cell",
    "to_cell",
    "ruleset",
    "ruleset_version",
    "ticket",
    "prompt",
    "at",
    "journaled",
];
const REQUEST_COLS: &[&str] = &["who", "req_key", "body_sha", "answer", "at"];

pub(crate) const APPEND_ONLY: [AppendOnly; 3] = [
    AppendOnly {
        table: "tickets",
        cols: TICKET_COLS,
        key: "id = NEW.id",
    },
    AppendOnly {
        table: "steps",
        cols: STEP_COLS,
        key: "id = NEW.id",
    },
    AppendOnly {
        table: "requests",
        cols: REQUEST_COLS,
        key: "who = NEW.who AND req_key = NEW.req_key",
    },
];

/// The columns of a span that never change, even while it runs.
pub(crate) const SPAN_FIXED: &[&str] = &["id", "run", "cell", "who", "kind", "start_at"];

/// `NEW.c IS OLD.c AND …` for each column but `journaled`, and the rowid.
fn same_cols(cols: &[&str]) -> String {
    let mut parts: Vec<String> = cols
        .iter()
        .filter(|c| **c != "journaled")
        .map(|c| format!("NEW.{c} IS OLD.{c}"))
        .collect();
    parts.push("NEW.rowid IS OLD.rowid".to_string());
    parts.join(" AND ")
}

fn raise_on(name: &str, event: &str, table: &str, when: &str) -> String {
    format!(
        "CREATE TRIGGER {name} BEFORE {event} ON {table} {when}\n\
         BEGIN SELECT RAISE(ABORT, 'append_only'); END;\n"
    )
}

fn reuse_trigger(table: &str, key: &str) -> String {
    let when = format!("WHEN EXISTS (SELECT 1 FROM {table} WHERE {key})");
    raise_on(&format!("{table}_no_reuse"), "INSERT", table, &when)
}

fn append_only_sql(t: &AppendOnly) -> String {
    let update_when = if t.cols.contains(&"journaled") {
        format!(
            "WHEN NOT (OLD.journaled = 0 AND NEW.journaled = 1 AND {})",
            same_cols(t.cols)
        )
    } else {
        String::new()
    };
    let mut sql = raise_on(
        &format!("{}_no_update", t.table),
        "UPDATE",
        t.table,
        &update_when,
    );
    sql.push_str(&raise_on(
        &format!("{}_no_delete", t.table),
        "DELETE",
        t.table,
        "",
    ));
    sql.push_str(&reuse_trigger(t.table, t.key));
    sql
}

/// A running span may change only its last_alive, end_at, ms, estimated and result; an ended
/// one nothing; none is deleted.
fn span_rules_sql() -> String {
    let fixed = same_cols(SPAN_FIXED);
    let mut sql = raise_on(
        "spans_no_update",
        "UPDATE",
        "spans",
        &format!("WHEN NOT (OLD.end_at IS NULL AND {fixed})"),
    );
    sql.push_str(&raise_on("spans_no_delete", "DELETE", "spans", ""));
    sql.push_str(&reuse_trigger("spans", "id = NEW.id"));
    sql
}

fn schema(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(TABLES_V1)?;
    for t in &APPEND_ONLY {
        tx.execute_batch(&append_only_sql(t))?;
    }
    tx.execute_batch(&span_rules_sql())
}

/// Why [`FlowDb::open`] did not open the file. Every refusal leaves the file as it was.
#[derive(Debug, thiserror::Error)]
pub enum FlowOpenError {
    #[error("dev-flow.sqlite is empty (0 bytes)")]
    Empty,
    #[error("dev-flow.sqlite has no version (user_version 0)")]
    NoVersion,
    #[error("dev-flow.sqlite cannot be read as a database: {0}")]
    Damaged(String),
    #[error("dev-flow.sqlite was written by a newer AIB (version {0}); update AIB first")]
    Newer(i64),
    #[error("dev-flow.sqlite: {0}")]
    Io(#[from] io::Error),
    #[error("dev-flow.sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("dev-flow.sqlite: the writer thread could not start")]
    Writer,
}

/// A table whose rows carry an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowTable {
    Projects,
    Tickets,
    Steps,
}

impl FlowTable {
    pub const ALL: [FlowTable; 3] = [FlowTable::Projects, FlowTable::Tickets, FlowTable::Steps];

    pub fn as_str(self) -> &'static str {
        match self {
            FlowTable::Projects => "projects",
            FlowTable::Tickets => "tickets",
            FlowTable::Steps => "steps",
        }
    }
}

/// The fixed `event_id` of a row's event in the main database.
pub fn event_id(table: FlowTable, id: &str) -> String {
    format!("dev-flow:{}:{id}", table.as_str())
}

/// A row whose event may not be in the main database yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unjournaled {
    pub table: FlowTable,
    pub id: String,
}

impl Unjournaled {
    pub fn event_id(&self) -> String {
        event_id(self.table, &self.id)
    }
}

/// One project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    pub station: String,
    pub budget_milli: Option<i64>,
    pub ruleset: String,
    pub rev: i64,
    pub tree_rev: i64,
    pub created_at: String,
    pub journaled: bool,
}

/// What a new project is made of (rev and tree_rev start at 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProject {
    pub id: String,
    pub name: String,
    pub station: String,
    pub budget_milli: Option<i64>,
    pub ruleset: String,
    pub created_at: String,
}

/// The request a write answers: who sent it, its idempotency key, the hash of its body and
/// the answer to give again for the same key and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub who: String,
    pub req_key: String,
    pub body_sha: String,
    pub answer: String,
    pub at: String,
}

/// What [`FlowDb::create_project`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Created {
    New(Box<ProjectRow>),
    /// The same key with the same body was answered before: that answer, nothing written.
    Replayed(String),
    /// The same key with another body: nothing written (`idem_conflict`).
    Conflict,
}

/// What [`FlowDb::rename_project`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Renamed {
    Done(Box<ProjectRow>),
    Missing,
    /// `rev` moved on since the caller read it (`revision_mismatch`): the row as it is now.
    Stale(Box<ProjectRow>),
}

/// One row of `spans` (FLOW 1.3 `Span`): `kind` is the record's word (`work`, `wait`,
/// `interrupted`, `wait_resource`), `run` the run's key. `end_at`, `ms` and `result` are empty
/// while it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanRow {
    pub id: String,
    pub run: String,
    pub cell: String,
    pub who: String,
    pub kind: String,
    pub start_at: String,
    pub last_alive: String,
    pub end_at: Option<String>,
    pub ms: Option<i64>,
    pub estimated: bool,
    pub result: Option<String>,
}

/// How a span ends: when, how long (never below 0), whether the length was reckoned from the
/// wall clock rather than measured, and the cell's outcome when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub end_at: String,
    pub ms: i64,
    pub estimated: bool,
    pub result: Option<String>,
}

/// A span to write: running (`ended` empty, `last_alive` its start), or already whole (an
/// interruption known from both ends; `last_alive` its end).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSpan {
    pub id: String,
    pub run: String,
    pub cell: String,
    pub who: String,
    pub kind: String,
    pub start_at: String,
    pub ended: Option<Ended>,
}

/// A running span to end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanClose {
    pub id: String,
    pub ended: Ended,
}

/// What a span write did. Anything but `Done` wrote nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanWrite {
    Done,
    /// This `who` has a running span already (the partial unique index `spans_one_open`).
    WhoBusy,
    /// A span to end is not running (ended already, or no such span).
    NotOpen,
}

const SPAN_SELECT: &str = "SELECT id, run, cell, who, kind, start_at, last_alive, end_at, ms, \
                           estimated, result FROM spans";

fn span_from(r: &Row<'_>) -> rusqlite::Result<SpanRow> {
    Ok(SpanRow {
        id: r.get(0)?,
        run: r.get(1)?,
        cell: r.get(2)?,
        who: r.get(3)?,
        kind: r.get(4)?,
        start_at: r.get(5)?,
        last_alive: r.get(6)?,
        end_at: r.get(7)?,
        ms: r.get(8)?,
        estimated: r.get::<_, i64>(9)? != 0,
        result: r.get(10)?,
    })
}

/// The insert met another running span of the same `who` (and nothing else did).
fn who_busy(e: &rusqlite::Error) -> bool {
    matches!(
        e,
        rusqlite::Error::SqliteFailure(f, Some(msg))
            if f.code == rusqlite::ErrorCode::ConstraintViolation && msg.contains("spans.who")
    )
}

/// End each of `close`, then write each of `open`, in one transaction (the caller's open
/// transaction: nothing is kept unless it commits).
fn chain_in(tx: &Transaction<'_>, close: &[SpanClose], open: &[NewSpan]) -> Result<SpanWrite> {
    for c in close {
        let n = tx.execute(
            "UPDATE spans SET end_at = ?2, ms = ?3, estimated = ?4, result = ?5
             WHERE id = ?1 AND end_at IS NULL",
            params![
                c.id,
                c.ended.end_at,
                c.ended.ms.max(0),
                i64::from(c.ended.estimated),
                c.ended.result
            ],
        )?;
        if n != 1 {
            return Ok(SpanWrite::NotOpen);
        }
    }
    for s in open {
        let (last_alive, end_at, ms, estimated, result) = match &s.ended {
            None => (&s.start_at, None, None, false, None),
            Some(e) => (
                &e.end_at,
                Some(&e.end_at),
                Some(e.ms.max(0)),
                e.estimated,
                e.result.as_ref(),
            ),
        };
        let wrote = tx.execute(
            "INSERT INTO spans (id, run, cell, who, kind, start_at, last_alive, end_at, ms,
                                estimated, result)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                s.id,
                s.run,
                s.cell,
                s.who,
                s.kind,
                s.start_at,
                last_alive,
                end_at,
                ms,
                i64::from(estimated),
                result
            ],
        );
        match wrote {
            Ok(_) => {}
            Err(e) if who_busy(&e) => return Ok(SpanWrite::WhoBusy),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(SpanWrite::Done)
}

const PROJECT_COLS: &str =
    "id, name, station, budget_milli, ruleset, rev, tree_rev, created_at, journaled";

fn project_from(r: &Row<'_>) -> rusqlite::Result<ProjectRow> {
    Ok(ProjectRow {
        id: r.get(0)?,
        name: r.get(1)?,
        station: r.get(2)?,
        budget_milli: r.get(3)?,
        ruleset: r.get(4)?,
        rev: r.get(5)?,
        tree_rev: r.get(6)?,
        created_at: r.get(7)?,
        journaled: r.get::<_, i64>(8)? != 0,
    })
}

fn project_in(c: &Connection, id: &str) -> rusqlite::Result<Option<ProjectRow>> {
    c.query_row(
        &format!("SELECT {PROJECT_COLS} FROM projects WHERE id = ?1"),
        params![id],
        project_from,
    )
    .optional()
}

fn side(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// The temporary name a missing file is built under: ours alone, next to the real one.
pub(crate) fn tmp_of(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(|| FLOW_FILE.into(), |n| n.to_string_lossy().into_owned());
    path.with_file_name(format!(".{name}.creating"))
}

fn remove_if_there(p: &Path) -> io::Result<()> {
    match std::fs::remove_file(p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Remove a temporary file a stopped run left, with its journal files; nothing else.
fn remove_tmp(tmp: &Path) -> io::Result<()> {
    remove_if_there(tmp)?;
    for s in ["-journal", "-wal", "-shm"] {
        remove_if_there(&side(tmp, s))?;
    }
    Ok(())
}

/// Give the finished temporary file the real name; never over a file already there
/// (`Ok(false)`, the temporary file is dropped and the one there is opened as it is).
pub(crate) fn publish(tmp: &Path, path: &Path) -> io::Result<bool> {
    let made = match std::fs::hard_link(tmp, path) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
        Err(e) => return Err(e),
    };
    std::fs::remove_file(tmp)?;
    Ok(made)
}

fn exists(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Build a missing file: `create_private` makes the empty temporary file for this user only
/// (aibd: `private_file_options` then `restrict_file`); tables and version go in; it is closed
/// with no journal left beside it; then it gets the real name.
fn create(
    path: &Path,
    create_private: &dyn Fn(&Path) -> io::Result<()>,
) -> std::result::Result<(), FlowOpenError> {
    let tmp = tmp_of(path);
    remove_tmp(&tmp)?; // a half-built file a stopped run left
    create_private(&tmp)?;
    let mut c = Connection::open_with_flags(
        &tmp,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let tx = c.transaction()?;
    schema(&tx)?;
    tx.pragma_update(None, "user_version", FLOW_SCHEMA)?;
    tx.commit()?;
    c.close().map_err(|(_, e)| e)?;
    if exists(&side(&tmp, "-journal"))? || exists(&side(&tmp, "-wal"))? {
        remove_tmp(&tmp)?;
        return Err(FlowOpenError::Io(io::Error::other(
            "the new file kept a journal after it was closed",
        )));
    }
    publish(&tmp, path)?;
    Ok(())
}

fn damaged(e: rusqlite::Error) -> FlowOpenError {
    FlowOpenError::Damaged(e.to_string())
}

/// Read an existing file read-only and say whether it may be opened for writing.
fn probe(path: &Path) -> std::result::Result<(), FlowOpenError> {
    if std::fs::metadata(path)?.len() == 0 {
        return Err(FlowOpenError::Empty);
    }
    let c = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(damaged)?;
    c.busy_timeout(Duration::from_secs(5))?;
    let v: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(damaged)?;
    if v == 0 {
        return Err(FlowOpenError::NoVersion);
    }
    if v > FLOW_SCHEMA {
        return Err(FlowOpenError::Newer(v));
    }
    let check: String = c
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(damaged)?;
    if check != "ok" {
        return Err(FlowOpenError::Damaged(check));
    }
    Ok(())
}

/// The writer's connection. `synchronous = FULL` on purpose (the message library has NORMAL):
/// tickets and step moves are the flow's proof, and losing the last one to a power cut is worse
/// than a slower write. `fullfsync` only does something on macOS.
fn configure(c: &Connection) -> rusqlite::Result<()> {
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "FULL")?;
    c.pragma_update(None, "fullfsync", 1)?;
    c.pragma_update(None, "recursive_triggers", 1)?;
    c.busy_timeout(Duration::from_secs(5))
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// AI Dev Flow's database: one writer thread, read connections per call.
pub struct FlowDb {
    path: PathBuf,
    tx: Option<mpsc::Sender<Job>>,
    writer: Option<JoinHandle<()>>,
}

impl FlowDb {
    /// Open `path` (building it when missing, see the module text) and start the writer.
    /// aibd keeps the error's text for the plugin's routes (503 with the reason) and starts.
    pub fn open(
        path: &Path,
        create_private: &dyn Fn(&Path) -> io::Result<()>,
    ) -> std::result::Result<FlowDb, FlowOpenError> {
        if !exists(path)? {
            create(path, create_private)?;
        }
        probe(path)?;
        let mut conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure(&conn)?;
        let (tx, rx) = mpsc::channel::<Job>();
        let writer = std::thread::Builder::new()
            .name("aib-dev-flow-writer".into())
            .spawn(move || {
                for job in rx {
                    job(&mut conn);
                }
            })
            .map_err(|_| FlowOpenError::Writer)?;
        Ok(FlowDb {
            path: path.to_path_buf(),
            tx: Some(tx),
            writer: Some(writer),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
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
        rrx.recv().map_err(|_| StoreError::WriterGone)?
    }

    fn read(&self) -> Result<Connection> {
        let c = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        c.busy_timeout(Duration::from_secs(5))?;
        Ok(c)
    }

    /// Write a new project and the request it answers in one transaction (`journaled` 0).
    /// The same key and body again: the first answer, nothing written; another body: Conflict.
    pub fn create_project(&self, p: NewProject, req: Request) -> Result<Created> {
        self.write(move |c| {
            let tx = c.transaction()?;
            let seen: Option<(String, String)> = tx
                .query_row(
                    "SELECT body_sha, answer FROM requests WHERE who = ?1 AND req_key = ?2",
                    params![req.who, req.req_key],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((sha, answer)) = seen {
                if sha == req.body_sha {
                    return Ok(Created::Replayed(answer));
                }
                return Ok(Created::Conflict);
            }
            tx.execute(
                &format!(
                    "INSERT INTO projects ({PROJECT_COLS})
                     VALUES (?1, ?2, ?3, ?4, ?5, 1, 1, ?6, 0)"
                ),
                params![
                    p.id,
                    p.name,
                    p.station,
                    p.budget_milli,
                    p.ruleset,
                    p.created_at
                ],
            )?;
            tx.execute(
                "INSERT INTO requests (who, req_key, body_sha, answer, at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![req.who, req.req_key, req.body_sha, req.answer, req.at],
            )?;
            let row = project_in(&tx, &p.id)?.ok_or(StoreError::Invalid("project not written"))?;
            tx.commit()?;
            Ok(Created::New(Box::new(row)))
        })
    }

    /// Rename a project if it is still at `expected_rev`; the change needs its event again.
    pub fn rename_project(&self, id: String, expected_rev: i64, name: String) -> Result<Renamed> {
        self.write(move |c| {
            let tx = c.transaction()?;
            match project_in(&tx, &id)? {
                None => Ok(Renamed::Missing),
                Some(now) if now.rev != expected_rev => Ok(Renamed::Stale(Box::new(now))),
                Some(_) => {
                    tx.execute(
                        "UPDATE projects SET name = ?1, rev = rev + 1, journaled = 0 WHERE id = ?2",
                        params![name, id],
                    )?;
                    let row =
                        project_in(&tx, &id)?.ok_or(StoreError::Invalid("project not written"))?;
                    tx.commit()?;
                    Ok(Renamed::Done(Box::new(row)))
                }
            }
        })
    }

    /// Every project, oldest first.
    pub fn projects(&self) -> Result<Vec<ProjectRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT {PROJECT_COLS} FROM projects ORDER BY created_at, id"
        ))?;
        let rows = st.query_map([], project_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn project(&self, id: &str) -> Result<Option<ProjectRow>> {
        let c = self.read()?;
        Ok(project_in(&c, id)?)
    }

    /// Rows whose event may be missing from the main database, table by table, oldest first.
    pub fn unjournaled(&self) -> Result<Vec<Unjournaled>> {
        let c = self.read()?;
        let mut out = Vec::new();
        for table in FlowTable::ALL {
            let sql = format!(
                "SELECT id FROM {} WHERE journaled = 0 ORDER BY rowid",
                table.as_str()
            );
            let mut st = c.prepare(&sql)?;
            let ids = st.query_map([], |r| r.get::<_, String>(0))?;
            for id in ids {
                out.push(Unjournaled { table, id: id? });
            }
        }
        Ok(out)
    }

    /// The row's event is in the main database. `false`: no such row, or marked already.
    pub fn mark_journaled(&self, table: FlowTable, id: String) -> Result<bool> {
        self.write(move |c| {
            let n = c.execute(
                &format!(
                    "UPDATE {} SET journaled = 1 WHERE id = ?1 AND journaled = 0",
                    table.as_str()
                ),
                params![id],
            )?;
            Ok(n > 0)
        })
    }

    /// Write a running span. A second running span of the same `who` is refused by the
    /// partial unique index (`WhoBusy`), nothing written.
    pub fn open_span(&self, s: NewSpan) -> Result<SpanWrite> {
        self.chain(Vec::new(), vec![s])
    }

    /// The span is still alive at `last_alive`. `false`: it has ended, or there is no such span.
    pub fn alive(&self, id: String, last_alive: String) -> Result<bool> {
        self.write(move |c| {
            let n = c.execute(
                "UPDATE spans SET last_alive = ?2 WHERE id = ?1 AND end_at IS NULL",
                params![id, last_alive],
            )?;
            Ok(n > 0)
        })
    }

    /// End a running span. `false`: it has ended already, or there is no such span.
    pub fn close(&self, id: String, ended: Ended) -> Result<bool> {
        let w = self.chain(vec![SpanClose { id, ended }], Vec::new())?;
        Ok(w == SpanWrite::Done)
    }

    /// End `close` and write `open` in one transaction, so a stop between them leaves no gap and
    /// no overlap: all of it, or (anything but `Done`) none of it.
    pub fn chain(&self, close: Vec<SpanClose>, open: Vec<NewSpan>) -> Result<SpanWrite> {
        self.write(move |c| {
            let tx = c.transaction()?;
            let w = chain_in(&tx, &close, &open)?;
            if w == SpanWrite::Done {
                tx.commit()?;
            }
            Ok(w)
        })
    }

    /// Every running span, in the order written.
    pub fn open_spans(&self) -> Result<Vec<SpanRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{SPAN_SELECT} WHERE end_at IS NULL ORDER BY rowid"
        ))?;
        let rows = st.query_map([], span_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Every span of one run, in the order written (not by `start_at`: a clock moved back
    /// writes an earlier time after a later one).
    pub fn spans_of(&self, run: &str) -> Result<Vec<SpanRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{SPAN_SELECT} WHERE run = ?1 ORDER BY rowid"))?;
        let rows = st.query_map(params![run], span_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

impl Drop for FlowDb {
    fn drop(&mut self) {
        drop(self.tx.take());
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private(p: &Path) -> io::Result<()> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)
            .map(|_| ())
    }

    fn open_at(p: &Path) -> FlowDb {
        match FlowDb::open(p, &private) {
            Ok(db) => db,
            Err(e) => panic!("open {}: {e}", p.display()),
        }
    }

    fn refused_with(p: &Path) -> FlowOpenError {
        match FlowDb::open(p, &private) {
            Ok(_) => panic!("{} opened", p.display()),
            Err(e) => e,
        }
    }

    fn raw(p: &Path) -> Connection {
        let c = Connection::open_with_flags(
            p,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .expect("raw open");
        c.busy_timeout(Duration::from_secs(5)).expect("busy");
        c
    }

    fn refused(r: rusqlite::Result<usize>) -> bool {
        matches!(r, Err(e) if e.to_string().contains("append_only"))
    }

    fn project(id: &str) -> NewProject {
        NewProject {
            id: id.into(),
            name: "first".into(),
            station: "draft".into(),
            budget_milli: None,
            ruleset: "builtin:general".into(),
            created_at: "2026-12-11T09:00:00.000Z".into(),
        }
    }

    fn request(key: &str, sha: &str) -> Request {
        Request {
            who: "page:1".into(),
            req_key: key.into(),
            body_sha: sha.into(),
            answer: format!("{{\"id\":\"{key}\"}}"),
            at: "2026-12-11T09:00:00.000Z".into(),
        }
    }

    // 1
    #[test]
    fn a_missing_file_is_built_with_its_version_and_no_temp_left() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        drop(db);
        let v: i64 = raw(&p)
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA);
        assert!(!tmp_of(&p).exists());
    }

    // 2
    #[test]
    fn a_left_temp_file_is_removed_and_nothing_else() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let tmp = tmp_of(&p);
        std::fs::write(&tmp, b"half").expect("tmp");
        std::fs::write(side(&tmp, "-wal"), b"half").expect("tmp wal");
        let other = d.path().join("other.sqlite.creating");
        std::fs::write(&other, b"keep").expect("other");
        drop(open_at(&p));
        assert!(!tmp.exists());
        assert!(!side(&tmp, "-wal").exists());
        assert_eq!(std::fs::read(&other).expect("other"), b"keep");
    }

    // 3
    #[test]
    fn an_empty_file_is_refused_and_left_as_it_is() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        std::fs::write(&p, b"").expect("empty");
        assert!(matches!(refused_with(&p), FlowOpenError::Empty));
        assert_eq!(std::fs::metadata(&p).expect("meta").len(), 0);
        assert!(!side(&p, "-wal").exists());
    }

    // 4
    #[test]
    fn a_file_without_a_version_is_refused_and_left_as_it_is() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        Connection::open(&p)
            .expect("make")
            .execute_batch("CREATE TABLE t (x INTEGER); INSERT INTO t VALUES (1);")
            .expect("table");
        let before = std::fs::read(&p).expect("bytes");
        assert!(matches!(refused_with(&p), FlowOpenError::NoVersion));
        assert_eq!(std::fs::read(&p).expect("bytes"), before);
    }

    // 5
    #[test]
    fn a_newer_file_is_refused() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        Connection::open(&p)
            .expect("make")
            .pragma_update(None, "user_version", FLOW_SCHEMA + 1)
            .expect("version");
        let before = std::fs::read(&p).expect("bytes");
        assert!(matches!(refused_with(&p), FlowOpenError::Newer(v) if v == FLOW_SCHEMA + 1));
        assert_eq!(std::fs::read(&p).expect("bytes"), before);
    }

    // 6
    #[test]
    fn a_file_that_is_not_a_database_is_refused_and_left_as_it_is() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let junk = vec![0x5a_u8; 8192];
        std::fs::write(&p, &junk).expect("junk");
        assert!(matches!(refused_with(&p), FlowOpenError::Damaged(_)));
        assert_eq!(std::fs::read(&p).expect("bytes"), junk);
    }

    // 7
    #[test]
    fn publish_never_replaces_a_file_already_there() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let tmp = tmp_of(&p);
        std::fs::write(&p, b"keep").expect("there");
        std::fs::write(&tmp, b"new").expect("tmp");
        assert!(!publish(&tmp, &p).expect("publish"));
        assert_eq!(std::fs::read(&p).expect("there"), b"keep");
        assert!(!tmp.exists());
    }

    // 8
    #[test]
    fn append_only_rows_refuse_update_delete_and_replace() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let _db = open_at(&p);
        let c = raw(&p);
        c.execute(
            "INSERT INTO tickets (id, project, item, kind, who, body, at, journaled)
             VALUES ('t1', 'p', 'i', 'claim', 'me', 'b', 'now', 0)",
            [],
        )
        .expect("ticket");
        assert!(refused(
            c.execute("UPDATE tickets SET body = 'x' WHERE id = 't1'", [])
        ));
        assert!(refused(c.execute(
            "UPDATE tickets SET journaled = 1, body = 'x' WHERE id = 't1'",
            []
        )));
        assert!(refused(
            c.execute("DELETE FROM tickets WHERE id = 't1'", [])
        ));
        assert!(refused(c.execute(
            "INSERT OR REPLACE INTO tickets (id, project, item, kind, who, body, at, journaled)
             VALUES ('t1', 'p', 'i', 'claim', 'me', 'other', 'now', 0)",
            []
        )));
        assert_eq!(
            c.execute("UPDATE tickets SET journaled = 1 WHERE id = 't1'", [])
                .expect("0 -> 1"),
            1
        );
        assert!(refused(c.execute(
            "UPDATE tickets SET journaled = 0 WHERE id = 't1'",
            []
        )));
        c.execute(
            "INSERT INTO steps (id, item, from_cell, to_cell, ruleset, ruleset_version, ticket,
                                prompt, at, journaled)
             VALUES ('s1', 'i', 'a', 'b', 'builtin:general', 1, NULL, 'go', 'now', 0)",
            [],
        )
        .expect("step");
        assert!(refused(
            c.execute("UPDATE steps SET ticket = 't1' WHERE id = 's1'", [])
        ));
        c.execute(
            "INSERT INTO requests (who, req_key, body_sha, answer, at)
             VALUES ('me', 'k', 'h', 'a', 'now')",
            [],
        )
        .expect("request");
        assert!(refused(c.execute("UPDATE requests SET answer = 'b'", [])));
        assert!(refused(c.execute("DELETE FROM requests", [])));
    }

    // 9
    #[test]
    fn a_replace_is_refused_with_recursive_triggers_off() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let _db = open_at(&p);
        let c = raw(&p);
        c.pragma_update(None, "recursive_triggers", 0).expect("off");
        c.execute(
            "INSERT INTO tickets (id, project, item, kind, who, body, at, journaled)
             VALUES ('t1', 'p', 'i', 'claim', 'me', 'b', 'now', 0)",
            [],
        )
        .expect("ticket");
        assert!(refused(c.execute(
            "INSERT OR REPLACE INTO tickets (id, project, item, kind, who, body, at, journaled)
             VALUES ('t1', 'p', 'i', 'claim', 'me', 'other', 'now', 0)",
            []
        )));
        let body: String = c
            .query_row("SELECT body FROM tickets WHERE id = 't1'", [], |r| r.get(0))
            .expect("body");
        assert_eq!(body, "b");
    }

    /// Every column of `spans`, in table order.
    const SPAN_COLS: &[&str] = &[
        "id",
        "run",
        "cell",
        "who",
        "kind",
        "start_at",
        "last_alive",
        "end_at",
        "ms",
        "estimated",
        "result",
    ];

    fn table_cols(c: &Connection, table: &str) -> Vec<String> {
        let mut st = c
            .prepare(&format!("PRAGMA table_info({table})"))
            .expect("table_info");
        let mut names = Vec::new();
        for n in st.query_map([], |r| r.get::<_, String>(1)).expect("rows") {
            names.push(n.expect("name"));
        }
        names
    }

    fn trigger_sql(c: &Connection, name: &str) -> String {
        c.query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = ?1",
            params![name],
            |r| r.get(0),
        )
        .expect("trigger")
    }

    // 10
    #[test]
    fn every_column_is_named_in_its_trigger() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let _db = open_at(&p);
        let c = raw(&p);
        for t in &APPEND_ONLY {
            assert_eq!(table_cols(&c, t.table), t.cols, "{}", t.table);
            if t.cols.contains(&"journaled") {
                let sql = trigger_sql(&c, &format!("{}_no_update", t.table));
                for col in t.cols.iter().filter(|c| **c != "journaled") {
                    assert!(
                        sql.contains(&format!("NEW.{col} IS OLD.{col}")),
                        "{} {col}",
                        t.table
                    );
                }
            }
        }
        assert_eq!(table_cols(&c, "spans"), SPAN_COLS);
        let sql = trigger_sql(&c, "spans_no_update");
        for col in SPAN_FIXED {
            assert!(
                sql.contains(&format!("NEW.{col} IS OLD.{col}")),
                "spans {col}"
            );
        }
    }

    // 11
    #[test]
    fn a_span_changes_while_it_runs_and_never_after() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let _db = open_at(&p);
        let c = raw(&p);
        c.execute(
            "INSERT INTO spans (id, run, cell, who, kind, start_at, last_alive)
             VALUES ('w1', 'task:1', 'build', 'seat:a', 'work', 't0', 't0')",
            [],
        )
        .expect("span");
        assert!(c
            .execute(
                "INSERT INTO spans (id, run, cell, who, kind, start_at, last_alive)
                 VALUES ('w2', 'task:2', 'build', 'seat:a', 'work', 't0', 't0')",
                [],
            )
            .is_err());
        assert!(refused(
            c.execute("UPDATE spans SET who = 'seat:b' WHERE id = 'w1'", [])
        ));
        assert_eq!(
            c.execute("UPDATE spans SET last_alive = 't1' WHERE id = 'w1'", [])
                .expect("alive"),
            1
        );
        assert_eq!(
            c.execute("UPDATE spans SET end_at = 't2', ms = 2 WHERE id = 'w1'", [])
                .expect("end"),
            1
        );
        assert!(refused(c.execute(
            "UPDATE spans SET last_alive = 't3' WHERE id = 'w1'",
            []
        )));
        assert!(refused(c.execute("DELETE FROM spans WHERE id = 'w1'", [])));
    }

    // 12
    #[test]
    fn the_same_key_answers_once_and_another_body_conflicts() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        let first = db
            .create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        assert!(matches!(first, Created::New(_)));
        let again = db
            .create_project(project("p1"), request("k1", "h1"))
            .expect("again");
        assert_eq!(again, Created::Replayed("{\"id\":\"k1\"}".into()));
        let other = db
            .create_project(project("p2"), request("k1", "h2"))
            .expect("other");
        assert_eq!(other, Created::Conflict);
        assert_eq!(db.projects().expect("list").len(), 1);
    }

    // 13
    #[test]
    fn a_stale_rev_is_refused_with_the_row_as_it_is() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        let done = db
            .rename_project("p1".into(), 1, "second".into())
            .expect("rename");
        let row = match done {
            Renamed::Done(row) => row,
            other => panic!("not renamed: {other:?}"),
        };
        assert_eq!((row.rev, row.name.as_str()), (2, "second"));
        let stale = db
            .rename_project("p1".into(), 1, "third".into())
            .expect("stale");
        let row = match stale {
            Renamed::Stale(row) => row,
            other => panic!("not stale: {other:?}"),
        };
        assert_eq!((row.rev, row.name.as_str()), (2, "second"));
        assert_eq!(
            db.rename_project("none".into(), 1, "x".into())
                .expect("missing"),
            Renamed::Missing
        );
    }

    // 14
    #[test]
    fn unjournaled_rows_are_listed_until_marked() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        let open = db.unjournaled().expect("list");
        assert_eq!(
            open,
            vec![Unjournaled {
                table: FlowTable::Projects,
                id: "p1".into()
            }]
        );
        assert_eq!(open[0].event_id(), "dev-flow:projects:p1");
        assert!(db
            .mark_journaled(FlowTable::Projects, "p1".into())
            .expect("mark"));
        assert!(db.unjournaled().expect("list").is_empty());
        assert!(!db
            .mark_journaled(FlowTable::Projects, "p1".into())
            .expect("again"));
    }

    // 15
    #[test]
    fn a_project_is_there_after_a_reopen() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let db = open_at(&p);
        let all = db.projects().expect("list");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, "p1");
    }

    // 16 (aeb5c L2) a stop that leaves -wal / -shm beside the file opens again, not 503
    #[test]
    fn a_stop_that_leaves_wal_and_shm_opens_again() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        assert!(side(&p, "-wal").exists());
        let e = tempfile::tempdir().expect("tempdir");
        let q = e.path().join(FLOW_FILE);
        std::fs::copy(&p, &q).expect("main");
        for s in ["-wal", "-shm"] {
            if side(&p, s).exists() {
                std::fs::copy(side(&p, s), side(&q, s)).expect("side");
            }
        }
        drop(db);
        let copy = open_at(&q);
        assert_eq!(copy.projects().expect("list").len(), 1);
    }

    fn running(id: &str, who: &str, at: &str) -> NewSpan {
        NewSpan {
            id: id.into(),
            run: "task:1".into(),
            cell: "build".into(),
            who: who.into(),
            kind: "work".into(),
            start_at: at.into(),
            ended: None,
        }
    }

    fn ended(at: &str, ms: i64) -> Ended {
        Ended {
            end_at: at.into(),
            ms,
            estimated: false,
            result: None,
        }
    }

    fn ids(rows: &[SpanRow]) -> Vec<&str> {
        rows.iter().map(|r| r.id.as_str()).collect()
    }

    // 17 one running span per who: a second is WhoBusy and not written; another who, or an
    // ended span of the same who, is
    #[test]
    fn open_span_refuses_a_second_running_span_of_the_same_who() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        let one = db.open_span(running("w1", "seat:a", "t0")).expect("1");
        assert_eq!(one, SpanWrite::Done);
        let two = db.open_span(running("w2", "seat:a", "t1")).expect("2");
        assert_eq!(two, SpanWrite::WhoBusy, "reason: two_running");
        let b = db.open_span(running("w3", "seat:b", "t1")).expect("b");
        assert_eq!(b, SpanWrite::Done);
        let whole = NewSpan {
            ended: Some(ended("t2", 5)),
            ..running("i1", "seat:a", "t1")
        };
        assert_eq!(db.open_span(whole).expect("whole"), SpanWrite::Done);
        let all = db.spans_of("task:1").expect("spans");
        assert_eq!(ids(&all), ["w1", "w3", "i1"]);
    }

    // 18 last_alive moves while the span runs, and not after it ended
    #[test]
    fn alive_moves_last_alive_only_while_the_span_runs() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        db.open_span(running("w1", "seat:a", "t0")).expect("open");
        assert!(db.alive("w1".into(), "t1".into()).expect("alive"));
        let open = db.open_spans().expect("open spans");
        assert_eq!(open[0].last_alive, "t1");
        assert!(db.close("w1".into(), ended("t2", 2)).expect("close"));
        let late = db.alive("w1".into(), "t3".into()).expect("ended");
        assert!(!late, "reason: alive_after_end");
        assert!(!db.alive("none".into(), "t3".into()).expect("none"));
        let all = db.spans_of("task:1").expect("spans");
        assert_eq!(all[0].last_alive, "t1");
    }

    // 19 a span ends once, with its length, estimated mark and result; never below 0
    #[test]
    fn close_ends_a_span_once() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        db.open_span(running("w1", "seat:a", "t0")).expect("open");
        let end = Ended {
            end_at: "t9".into(),
            ms: 900,
            estimated: true,
            result: Some("ok".into()),
        };
        assert!(db.close("w1".into(), end).expect("close"));
        let again = db.close("w1".into(), ended("t10", 1)).expect("again");
        assert!(!again, "reason: closed_twice");
        let all = db.spans_of("task:1").expect("spans");
        let w1 = &all[0];
        assert_eq!(w1.end_at.as_deref(), Some("t9"));
        assert_eq!((w1.ms, w1.estimated), (Some(900), true));
        assert_eq!(w1.result.as_deref(), Some("ok"));
        db.open_span(running("w2", "seat:a", "t9")).expect("open");
        assert!(db.close("w2".into(), ended("t8", -5)).expect("back"));
        let all = db.spans_of("task:1").expect("spans");
        assert_eq!(all[1].ms, Some(0), "reason: negative_ms");
    }

    // 20 only running spans are listed as open
    #[test]
    fn open_spans_lists_only_running_spans() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        db.open_span(running("w1", "seat:a", "t0")).expect("open");
        db.open_span(running("w2", "seat:b", "t0")).expect("open");
        db.close("w1".into(), ended("t1", 1)).expect("close");
        let open = db.open_spans().expect("open spans");
        assert_eq!(ids(&open), ["w2"]);
    }

    // 21 a run's spans in the order written, even when a moved clock wrote an earlier time later
    #[test]
    fn spans_of_lists_a_runs_spans_in_the_order_written() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        let late = "2026-12-11T10:00:00.000Z";
        let early = "2026-12-11T09:00:00.000Z";
        db.open_span(running("w1", "seat:a", late)).expect("open");
        db.close("w1".into(), ended(early, 1)).expect("close");
        db.open_span(running("w2", "seat:a", early)).expect("open");
        let other = NewSpan {
            run: "task:2".into(),
            ..running("x1", "seat:b", early)
        };
        db.open_span(other).expect("other run");
        let all = db.spans_of("task:1").expect("spans");
        assert_eq!(ids(&all), ["w1", "w2"]);
    }

    // 22 a chain is all or nothing: a busy who or a span already ended leaves everything as it was
    #[test]
    fn a_chain_writes_all_of_it_or_none() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        db.open_span(running("w1", "seat:a", "t0")).expect("open");
        let close = SpanClose {
            id: "w1".into(),
            ended: ended("t1", 1),
        };
        let a1 = running("a1", "seat:a", "t1");
        let a2 = running("a2", "seat:a", "t1");
        let busy = db.chain(vec![close.clone()], vec![a1.clone(), a2]);
        assert_eq!(busy.expect("busy"), SpanWrite::WhoBusy);
        let open = db.open_spans().expect("open");
        assert_eq!(ids(&open), ["w1"], "reason: half_written");
        let done = db.chain(vec![close.clone()], vec![a1]).expect("done");
        assert_eq!(done, SpanWrite::Done);
        let b = running("a3", "seat:b", "t2");
        let stale = db.chain(vec![close], vec![b]).expect("stale");
        assert_eq!(stale, SpanWrite::NotOpen, "reason: closed_again");
        let all = db.spans_of("task:1").expect("spans");
        assert_eq!(ids(&all), ["w1", "a1"]);
    }
}
