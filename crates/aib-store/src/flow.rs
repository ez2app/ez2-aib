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
//! **Version 2** (FLOW 1.2 做法 r3 §2B): `item_roles`, who writes and who reviews an item, only
//! added (a change is a cancelling row and a new one), with the same three triggers. A version 1
//! file is brought up in one transaction when it opens; a new file is built through the same
//! steps ([`migrate`]).
//!
//! **Version 3** (FLOW 甲段其餘 做法 r2 §A, 5.1.4): `item_tests`, an item's 怎麼試 one line a
//! row under a number the item keeps (3.1 r2 N2: 「同一行」 is this number). A number is given
//! once and never again: a line changed is a new row with the same number, a line taken off a
//! row `active` 0 that leaves its number empty; nothing is numbered again. Only added, with the
//! same three triggers. A version 2 file is brought up in the same one transaction, each item's
//! `how_to_test` text cut into its lines, numbered from 1.
//!
//! **Version 4** (FLOW 甲段其餘 做法 r2 §C, 3.4.0 等資源): `item_needs`, the disk space a claim
//! ticket says its task needs (written in the ticket's own transaction), and `resource_marks`,
//! a task held before a step for want of space: `waiting` when it stops, `resumed` when the
//! space came back, `asked` when it waited 24 hours (等你按). A task's state is its last mark;
//! the waiting list is every task whose last mark is `waiting`, so a restart reads it from here.
//! Both only added, with the same three triggers; a version 3 file only gets the two tables.
//!
//! **Version 5** (FLOW 甲段其餘 做法 r2 §E, 6.1 驗收): `item_sendbacks`, the person's 「不對」:
//! a row a verdict `not_ok`, under the verdict ticket's id and written in its transaction, with
//! the done ticket it is about, the lines of 怎麼試 that failed (by number), what the person saw,
//! the writer it goes back to (the latest seat named to write, or none) and whether that seat was
//! there to be told. Only added, with the same three triggers; its event is
//! `dev_flow.item.sent_back`, journaled as a ticket's. A version 4 file only gets the table.
//!
//! **Version 6** (FLOW 3.1 做法 r3 §2, §3): `ticket_checks`, what AIB filled in itself on a
//! claim, done or review ticket, written in the ticket's own transaction: the head of the seat's
//! work at that moment (always full length; empty when AIB could not read it, 沒辦法核), the
//! ticket it is about (a done: its claim; a review: the done it reviews), a review's verdict, and
//! the checked fields as JSON with their kinds (AIB 核過 / AI 說的 / 沒辦法核, decided by AIB).
//! A step move a ticket makes ([`StepWrite`]) is written in that same transaction with the time
//! spans it ends and begins, or nothing is. Only added, with the same three triggers; a version 5
//! file only gets the table (a version 4 file gets version 5's first, then this one).
//!
//! **Version 12** (FLOW 3.3.5 做法 r3 §6, §8; 18992 r1 M3): `proposals`, a task the person
//! proposes under a small item (a change of its words is a new `rev` of the same id), and
//! `estimates`, the minutes the small item's writer gives one rev of it. Neither touches
//! `items`: a proposal becomes an item only when the person accepts it in the owner's window
//! ([`FlowDb::accept_proposal`]), so nothing claims it before. An estimate counts only for the
//! rev it names: the words changed after it, it no longer does. The item an accept writes has
//! the id [`item_of_proposal`] gives, so a proposal is accepted once. Both only added, with the
//! same three triggers; an older file only gets the two tables, in the same one transaction as
//! its `user_version` ([`upgrade`]). Numbered 12 on this branch only (7-11 are other branches'
//! steps; [`V_PROPOSALS`] is renumbered when they meet). Once a file is at this version an
//! older aibd does not open it (`Newer`, the file left as it is).
//!
//! Same shape as [`crate::MessageDb`]: one writer thread, read connections per call.

use crate::{Result, StoreError};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row, Transaction};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

/// The version that adds `proposals` and `estimates` (3.3.5). 7-11 are other branches' steps:
/// this one is renumbered when they meet, the steps staying in [`migrate`]'s order.
pub const V_PROPOSALS: i64 = 12;
/// `PRAGMA user_version` this build writes and reads.
pub const FLOW_SCHEMA: i64 = V_PROPOSALS;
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

/// Version 2 (FLOW 1.2 做法 r3 §2B, aeb5c L3): who writes and who reviews an item. A row is
/// `active` 1 (named) or 0 (cancelled); the list in force is each (item, role, seat)'s last row
/// that is active. `set_by` is the person's page that set it.
const TABLES_V2: &str = "
CREATE TABLE item_roles (
    id     TEXT PRIMARY KEY,
    item   TEXT NOT NULL,
    role   TEXT NOT NULL,
    seat   TEXT NOT NULL,
    active INTEGER NOT NULL,
    set_by TEXT NOT NULL,
    at     TEXT NOT NULL
);
CREATE INDEX item_roles_of ON item_roles (item, role, seat);
";

/// Version 3 (FLOW 甲段其餘 做法 r2 §A): an item's 怎麼試, a row a line. `n` is the line's
/// number in its item, `rev` the item's rev the row was written at, `active` 0 a line taken off.
/// The lines in force are each (item, n)'s last row, when it is active.
const TABLES_V3: &str = "
CREATE TABLE item_tests (
    item   TEXT NOT NULL,
    n      INTEGER NOT NULL,
    rev    INTEGER NOT NULL,
    text   TEXT NOT NULL,
    active INTEGER NOT NULL,
    at     TEXT NOT NULL,
    PRIMARY KEY (item, n, rev)
);
";

/// Version 4 (FLOW 甲段其餘 做法 r2 §C, 3.4.0): the space a claim says its task needs, and the
/// marks of a task held for want of it. `since_ms` is the wall clock (Unix ms) the wait began,
/// the same on every mark of one wait; `free` the bytes free when the mark was written, NULL
/// when they could not be read.
const TABLES_V4: &str = "
CREATE TABLE item_needs (
    ticket TEXT PRIMARY KEY,
    item   TEXT NOT NULL,
    bytes  INTEGER NOT NULL,
    at     TEXT NOT NULL
);
CREATE INDEX item_needs_of ON item_needs (item);
CREATE TABLE resource_marks (
    id        TEXT PRIMARY KEY,
    item      TEXT NOT NULL,
    state     TEXT NOT NULL,
    from_cell TEXT NOT NULL,
    to_cell   TEXT NOT NULL,
    who       TEXT NOT NULL,
    need      INTEGER NOT NULL,
    free      INTEGER,
    since_ms  INTEGER NOT NULL,
    at        TEXT NOT NULL
);
CREATE INDEX resource_marks_of ON resource_marks (item);
";

/// Version 5 (FLOW 甲段其餘 做法 r2 §E, 6.1): the person's 「不對」, a row a verdict `not_ok`
/// (`id` is the verdict ticket's). `lines` the numbers of 怎麼試 that failed, comma-separated;
/// `saw` the person's own words; `writer` the seat it went back to (NULL: none named) and
/// `writer_name` that seat's name as the main database had it; `told` 1 when that seat was there
/// (open, not archived) and aibd told it.
const TABLES_V5: &str = "
CREATE TABLE item_sendbacks (
    id          TEXT PRIMARY KEY,
    project     TEXT NOT NULL,
    item        TEXT NOT NULL,
    done_ticket TEXT NOT NULL,
    lines       TEXT NOT NULL,
    saw         TEXT NOT NULL,
    writer      TEXT,
    writer_name TEXT,
    told        INTEGER NOT NULL,
    at          TEXT NOT NULL,
    journaled   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX item_sendbacks_of ON item_sendbacks (item);
";

/// Version 6 (FLOW 3.1 做法 r3 §2, §3): what AIB filled in itself on a ticket. `head` is the
/// seat's head (40 hex) when the ticket was filed, NULL when it could not be read; `about` the
/// claim a done counts from, the done a review is about; `verdict` a review's `pass` or `fail`;
/// `checks` the checked fields as JSON, each with its kind.
const TABLES_V6: &str = "
CREATE TABLE ticket_checks (
    ticket  TEXT PRIMARY KEY,
    item    TEXT NOT NULL,
    head    TEXT,
    about   TEXT,
    verdict TEXT,
    checks  TEXT NOT NULL,
    at      TEXT NOT NULL
);
CREATE INDEX ticket_checks_of ON ticket_checks (item);
";

/// Version [`V_PROPOSALS`] (FLOW 3.3.5 做法 r3 §6): a task proposed under a small item
/// (`parent`), a row a rev of its words, `who` the page that wrote it; an estimate of one rev of
/// it by the seat `who`, in minutes, with its reason.
const TABLES_V12: &str = "
CREATE TABLE proposals (
    id          TEXT NOT NULL,
    rev         INTEGER NOT NULL,
    project     TEXT NOT NULL,
    parent      TEXT NOT NULL,
    name        TEXT NOT NULL,
    how_to_test TEXT NOT NULL,
    who         TEXT NOT NULL,
    at          TEXT NOT NULL,
    PRIMARY KEY (id, rev)
);
CREATE INDEX proposals_of ON proposals (project, parent);
CREATE TABLE estimates (
    id           TEXT PRIMARY KEY,
    proposal     TEXT NOT NULL,
    proposal_rev INTEGER NOT NULL,
    minutes      INTEGER NOT NULL,
    why          TEXT NOT NULL,
    who          TEXT NOT NULL,
    at           TEXT NOT NULL
);
CREATE INDEX estimates_of ON estimates (proposal);
";

/// An append-only table: its columns in table order (a test holds them to `PRAGMA table_info`)
/// and the condition naming an existing row with the new row's key.
pub(crate) struct AppendOnly {
    pub(crate) table: &'static str,
    pub(crate) cols: &'static [&'static str],
    key: &'static str,
    /// The version that made the table (its triggers are made in the same step).
    since: i64,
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
const ROLE_COLS: &[&str] = &["id", "item", "role", "seat", "active", "set_by", "at"];
const LINE_COLS: &[&str] = &["item", "n", "rev", "text", "active", "at"];
const NEED_COLS: &[&str] = &["ticket", "item", "bytes", "at"];
const CHECK_COLS: &[&str] = &["ticket", "item", "head", "about", "verdict", "checks", "at"];
const MARK_COLS: &[&str] = &[
    "id",
    "item",
    "state",
    "from_cell",
    "to_cell",
    "who",
    "need",
    "free",
    "since_ms",
    "at",
];
const PROPOSAL_COLS: &[&str] = &[
    "id",
    "rev",
    "project",
    "parent",
    "name",
    "how_to_test",
    "who",
    "at",
];
const ESTIMATE_COLS: &[&str] = &[
    "id",
    "proposal",
    "proposal_rev",
    "minutes",
    "why",
    "who",
    "at",
];
const SENDBACK_COLS: &[&str] = &[
    "id",
    "project",
    "item",
    "done_ticket",
    "lines",
    "saw",
    "writer",
    "writer_name",
    "told",
    "at",
    "journaled",
];

pub(crate) const APPEND_ONLY: [AppendOnly; 11] = [
    AppendOnly {
        table: "tickets",
        cols: TICKET_COLS,
        key: "id = NEW.id",
        since: 1,
    },
    AppendOnly {
        table: "steps",
        cols: STEP_COLS,
        key: "id = NEW.id",
        since: 1,
    },
    AppendOnly {
        table: "requests",
        cols: REQUEST_COLS,
        key: "who = NEW.who AND req_key = NEW.req_key",
        since: 1,
    },
    AppendOnly {
        table: "item_roles",
        cols: ROLE_COLS,
        key: "id = NEW.id",
        since: 2,
    },
    AppendOnly {
        table: "item_tests",
        cols: LINE_COLS,
        key: "item = NEW.item AND n = NEW.n AND rev = NEW.rev",
        since: 3,
    },
    AppendOnly {
        table: "item_needs",
        cols: NEED_COLS,
        key: "ticket = NEW.ticket",
        since: 4,
    },
    AppendOnly {
        table: "resource_marks",
        cols: MARK_COLS,
        key: "id = NEW.id",
        since: 4,
    },
    AppendOnly {
        table: "item_sendbacks",
        cols: SENDBACK_COLS,
        key: "id = NEW.id",
        since: 5,
    },
    AppendOnly {
        table: "ticket_checks",
        cols: CHECK_COLS,
        key: "ticket = NEW.ticket",
        since: 6,
    },
    AppendOnly {
        table: "proposals",
        cols: PROPOSAL_COLS,
        key: "id = NEW.id AND rev = NEW.rev",
        since: V_PROPOSALS,
    },
    AppendOnly {
        table: "estimates",
        cols: ESTIMATE_COLS,
        key: "id = NEW.id",
        since: V_PROPOSALS,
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

/// The append-only triggers of the tables version `v` made.
fn triggers_of(tx: &Transaction<'_>, v: i64) -> rusqlite::Result<()> {
    for t in APPEND_ONLY.iter().filter(|t| t.since == v) {
        tx.execute_batch(&append_only_sql(t))?;
    }
    Ok(())
}

/// Bring a file at version `from` (0: a new one) to [`FLOW_SCHEMA`], one version after the
/// other, inside the caller's transaction; the caller writes `user_version`.
fn migrate(tx: &Transaction<'_>, from: i64) -> rusqlite::Result<()> {
    if from < 1 {
        tx.execute_batch(TABLES_V1)?;
        triggers_of(tx, 1)?;
        tx.execute_batch(&span_rules_sql())?;
    }
    if from < 2 {
        tx.execute_batch(TABLES_V2)?;
        triggers_of(tx, 2)?;
    }
    if from < 3 {
        tx.execute_batch(TABLES_V3)?;
        triggers_of(tx, 3)?;
        lines_from_text(tx)?;
    }
    if from < 4 {
        tx.execute_batch(TABLES_V4)?;
        triggers_of(tx, 4)?;
    }
    if from < 5 {
        tx.execute_batch(TABLES_V5)?;
        triggers_of(tx, 5)?;
    }
    if from < 6 {
        tx.execute_batch(TABLES_V6)?;
        triggers_of(tx, 6)?;
    }
    if from < V_PROPOSALS {
        tx.execute_batch(TABLES_V12)?;
        triggers_of(tx, V_PROPOSALS)?;
    }
    Ok(())
}

/// The time now as the file writes times (UTC, milliseconds).
const NOW_SQL: &str = "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";

/// Version 3 on a file with items: each item's 怎麼試 as it was, a row a line numbered from 1 in
/// its order (blank lines left out), at the item's rev.
fn lines_from_text(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let at: String = tx.query_row(NOW_SQL, [], |r| r.get(0))?;
    let items: Vec<(String, i64, String)> = {
        let mut st = tx.prepare("SELECT id, rev, how_to_test FROM items ORDER BY rowid")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (item, rev, text) in items {
        let mut n = 0;
        for line in test_lines(&text) {
            n += 1;
            insert_line(tx, &item, n, rev, line, true, &at)?;
        }
    }
    Ok(())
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
    /// The person's 「不對」 (version 5).
    SendBacks,
}

impl FlowTable {
    pub const ALL: [FlowTable; 4] = [
        FlowTable::Projects,
        FlowTable::Tickets,
        FlowTable::Steps,
        FlowTable::SendBacks,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FlowTable::Projects => "projects",
            FlowTable::Tickets => "tickets",
            FlowTable::Steps => "steps",
            FlowTable::SendBacks => "item_sendbacks",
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

/// `tickets.who` of a ticket the person filed from the page (FLOW 1.2 做法 r3 §2B: 本人).
pub const PERSON: &str = "person";
/// How deep an item sits under its project at most (a small item 1, a task 2, one more).
pub const ITEM_LEVEL_MAX: i64 = 3;

/// A ticket's kind. A verdict is the person's 對 / 不對 on the latest done ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketKind {
    Claim,
    Done,
    Review,
    Verdict,
}

impl TicketKind {
    pub const ALL: [TicketKind; 4] = [
        TicketKind::Claim,
        TicketKind::Done,
        TicketKind::Review,
        TicketKind::Verdict,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TicketKind::Claim => "claim",
            TicketKind::Done => "done",
            TicketKind::Review => "review",
            TicketKind::Verdict => "verdict",
        }
    }

    /// The kind written as `word`; none for a word this build does not write.
    pub fn parse(word: &str) -> Option<TicketKind> {
        TicketKind::ALL.into_iter().find(|k| k.as_str() == word)
    }
}

/// A seat's part in an item: it writes it, or it reviews it (several seats may review one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Write,
    Review,
}

impl Role {
    pub const ALL: [Role; 2] = [Role::Write, Role::Review];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Write => "write",
            Role::Review => "review",
        }
    }

    /// The role written as `word`; none for another word.
    pub fn parse(word: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.as_str() == word)
    }
}

/// Who files a ticket: the person from the page, or a seat as its token says (never as a
/// request's body says).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filer {
    Person,
    Seat(String),
}

impl Filer {
    /// What `tickets.who` holds for this filer.
    pub fn who(&self) -> &str {
        match self {
            Filer::Person => PERSON,
            Filer::Seat(seat) => seat.as_str(),
        }
    }
}

/// One item (a small item or a task) of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRow {
    pub id: String,
    pub project: String,
    pub parent: Option<String>,
    pub level: i64,
    pub ord: i64,
    pub name: String,
    pub how_to_test: String,
    pub est_min: Option<i64>,
    pub skip_at: Option<String>,
    pub skip_why: Option<String>,
    pub ruleset: Option<String>,
    pub extra_rules: Option<String>,
    pub rev: i64,
    /// 怎麼試 in force, by number (version 3).
    pub tests: Vec<TestLine>,
}

/// One line of an item's 怎麼試 in force: its number in the item and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestLine {
    pub n: i64,
    pub text: String,
}

/// A line as an edit wants it: `n` keeps that line in force (its text may change); none adds a
/// line under the next number the item never had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestEdit {
    pub n: Option<i64>,
    pub text: String,
}

/// The lines of 怎麼試 in a text: each line trimmed, blank ones left out.
pub fn test_lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect()
}

/// A new item: under its project, or under `parent` one level deeper; last of its siblings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewItem {
    pub id: String,
    pub project: String,
    pub parent: Option<String>,
    pub name: String,
    pub how_to_test: String,
    pub est_min: Option<i64>,
}

/// An item changed if it is still at `rev`; a field left empty stays as it is. `tests` is the
/// whole list of lines wanted ([`TestEdit`]); `how_to_test` alone is cut into lines, a line with
/// the very text of a line in force keeping its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemEdit {
    pub id: String,
    pub rev: i64,
    pub name: Option<String>,
    pub how_to_test: Option<String>,
    pub est_min: Option<i64>,
    pub tests: Option<Vec<TestEdit>>,
}

/// An item put under `parent` (none: under its project) at `position` among its siblings (1
/// the first; past the last, the last), if the project's tree is still at `tree_rev`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemMove {
    pub id: String,
    pub parent: Option<String>,
    pub position: i64,
    pub tree_rev: i64,
}

/// An item put aside (先不做) if it is still at `rev`: when (the request's time) and why. The
/// item stays; nothing under it changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSkip {
    pub id: String,
    pub rev: i64,
    pub why: String,
}

/// A project and its items, read at one moment: by level, then parent, then place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    pub project: ProjectRow,
    pub items: Vec<ItemRow>,
}

/// One ticket as the file holds it (`kind` as written, so a newer kind still reads).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketRow {
    pub id: String,
    pub project: String,
    pub item: String,
    pub kind: String,
    pub who: String,
    pub body: String,
    pub at: String,
}

/// A ticket to file on `item`; its project and author come from the file and the filer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTicket {
    pub id: String,
    pub item: String,
    pub kind: TicketKind,
    pub body: String,
    pub at: String,
}

/// One step move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepRow {
    pub id: String,
    pub item: String,
    pub from_cell: String,
    pub to_cell: String,
    pub ruleset: String,
    pub ruleset_version: i64,
    pub ticket: Option<String>,
    pub prompt: String,
    pub at: String,
}

/// One row of `item_roles`: a seat named in (`active`) or taken off (not) a role of an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRow {
    pub id: String,
    pub item: String,
    pub role: String,
    pub seat: String,
    pub active: bool,
    pub set_by: String,
    pub at: String,
}

/// A role row to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRole {
    pub id: String,
    pub item: String,
    pub role: Role,
    pub seat: String,
    pub active: bool,
    pub set_by: String,
    pub at: String,
}

/// The request a write answers, before its answer is known: who sent it, its idempotency key,
/// the hash of its body and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReqKey {
    pub who: String,
    pub req_key: String,
    pub body_sha: String,
    pub at: String,
}

/// A task's [`ResourceMark::state`]: held before a step, waiting for disk space (等資源).
pub const MARK_WAITING: &str = "waiting";
/// The space came back and the held step went on.
pub const MARK_RESUMED: &str = "resumed";
/// It waited 24 hours: the person is asked (等你按); only the person looks again.
pub const MARK_ASKED: &str = "asked";

/// One row of `resource_marks` (version 4): a task held before its step `from_cell` →
/// `to_cell` for want of space, as `who` worked it. `need` and `free` are bytes (`free` none:
/// not readable); `since_ms` the wall clock the wait began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceMark {
    pub id: String,
    pub item: String,
    pub state: String,
    pub from_cell: String,
    pub to_cell: String,
    pub who: String,
    pub need: i64,
    pub free: Option<i64>,
    pub since_ms: i64,
    pub at: String,
}

/// One row of `item_sendbacks` (version 5): the person's 「不對」 on `done_ticket`, under the
/// verdict ticket's `id`. `lines` are numbers of the item's 怎麼試 in force when it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendBackRow {
    pub id: String,
    pub project: String,
    pub item: String,
    pub done_ticket: String,
    pub lines: Vec<i64>,
    pub saw: String,
    pub writer: Option<String>,
    pub writer_name: Option<String>,
    pub told: bool,
    pub at: String,
}

/// What a 「不對」 adds to its verdict: the lines that failed (each 1 or more, named once), what
/// the person saw, and the writer as the caller found it (the latest seat named to write, its
/// name, and whether it is there to be told).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSendBack {
    pub lines: Vec<i64>,
    pub saw: String,
    pub writer: Option<String>,
    pub writer_name: Option<String>,
    pub told: bool,
}

/// A 「不對」 written: its verdict ticket and its row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentBack {
    pub ticket: TicketRow,
    pub back: SendBackRow,
}

/// One row of `ticket_checks` (version 6): what AIB filled in itself on the ticket `ticket`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRow {
    pub ticket: String,
    pub item: String,
    pub head: Option<String>,
    pub about: Option<String>,
    pub verdict: Option<String>,
    pub checks: String,
}

/// What AIB filled in on a ticket being filed; its ticket and item are the ticket's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCheck {
    pub head: Option<String>,
    pub about: Option<String>,
    pub verdict: Option<String>,
    pub checks: String,
}

/// A step move and the spans it ends and begins, written in one transaction (3.1, 1.1): only
/// while the item's last step is still `after` (none: it has none) and every span to end still
/// runs; else nothing of it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepWrite {
    pub after: Option<String>,
    pub step: StepRow,
    pub close: Vec<SpanClose>,
    pub open: Vec<NewSpan>,
}

/// What a ticket brings with it into its transaction (each may be none): a claim's disk space
/// in bytes, AIB's own checks, and the step it moves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketExtra {
    pub need: Option<i64>,
    pub check: Option<NewCheck>,
    pub step: Option<StepWrite>,
}

/// A proposal's id: this and 16 hex digits (aibd gives it).
pub const PROPOSAL_ID_PREFIX: &str = "dfq_";
/// The prefix of the items aibd writes (`dev_flow_api::ITEM_ID_PREFIX`, a test holds them
/// the same).
pub const ITEM_PREFIX: &str = "dfi_";

/// The id of the item a proposal becomes when it is accepted: its own digits under the item
/// prefix. The item there already is the proposal accepted ([`FlowRefused::AlreadyAccepted`]).
pub fn item_of_proposal(proposal: &str) -> String {
    let digits = proposal
        .strip_prefix(PROPOSAL_ID_PREFIX)
        .unwrap_or(proposal);
    format!("{ITEM_PREFIX}{digits}")
}

/// A task proposed under a small item (`parent`, level 1); its project is the parent's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProposal {
    pub id: String,
    pub parent: String,
    pub name: String,
    pub how_to_test: String,
    pub who: String,
}

/// A proposal's words changed, if it is still at `rev`: a new row at the next rev.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalEdit {
    pub id: String,
    pub rev: i64,
    pub name: String,
    pub how_to_test: String,
    pub who: String,
}

/// An estimate of one rev of a proposal, by the seat `who`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEstimate {
    pub id: String,
    pub proposal: String,
    pub proposal_rev: i64,
    pub minutes: i64,
    pub why: String,
    pub who: String,
}

/// One estimate as the file holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstimateRow {
    pub id: String,
    pub proposal: String,
    pub proposal_rev: i64,
    pub minutes: i64,
    pub why: String,
    pub who: String,
    pub at: String,
}

/// A proposal at its latest rev, its latest estimate (of any rev: it counts only when its
/// `proposal_rev` is `rev`) and the item it became, once accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalRow {
    pub id: String,
    pub rev: i64,
    pub project: String,
    pub parent: String,
    pub name: String,
    pub how_to_test: String,
    pub who: String,
    pub at: String,
    pub estimate: Option<EstimateRow>,
    pub accepted: Option<String>,
}

impl ProposalRow {
    /// Estimated for the words it has now: the only state it may be accepted in.
    pub fn estimated(&self) -> bool {
        self.estimate
            .as_ref()
            .is_some_and(|e| e.proposal_rev == self.rev)
    }
}

/// The person's accept of a proposal at `rev`, with the estimate the owner's window showed:
/// another rev or a later estimate since is refused and nothing is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalAccept {
    pub proposal: String,
    pub rev: i64,
    pub estimate: String,
}

/// Why a write of items, tickets or roles was refused. Nothing of the write is in the file;
/// the request is, only when the caller's [`Keep`] keeps that refusal under its key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowRefused {
    ProjectMissing,
    ItemMissing,
    /// The parent is at [`ITEM_LEVEL_MAX`] already.
    TooDeep,
    /// `rev` moved on since the caller read it (`revision_mismatch`): the rev now.
    Stale(i64),
    /// A seat filing on an item it is not named on in that role, or a verdict.
    NotAssigned,
    /// A review or a verdict with no done ticket to be about.
    NoDoneTicket,
    /// A review by whoever filed the latest done ticket.
    ReviewerIsAuthor,
    /// A seat named to review an item it writes, or to write one it reviews.
    ReviewerIsWriter,
    /// A verdict whose done ticket is no longer the latest.
    DoneChanged,
    /// The project's `tree_rev` moved on since the caller read it (`revision_mismatch`): the
    /// tree_rev now.
    TreeStale(i64),
    /// An item moved under itself or under an item that sits under it.
    Cycle,
    /// An item put aside (先不做) already.
    AlreadySkipped,
    /// A line of 怎麼試 named by a number that is not in force (taken off, or never given).
    LineMissing(i64),
    /// The step a ticket moves was planned on a last step or a running span that changed
    /// before it was written (3.1): nothing written, the ticket may be filed again.
    StepMoved,
    /// A task proposed under a small item the person already accepted (3.3.5: back to the
    /// discussion to add more).
    ItemDone,
    /// A proposal under an item that is not a small item (level 1).
    NotSmallItem,
    /// No such proposal.
    ProposalMissing,
    /// A proposal accepted (or estimated, or changed) after it became an item.
    AlreadyAccepted,
    /// A proposal accepted with no estimate of the words it has now.
    NotEstimated,
}

/// What a write of items, tickets or roles did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrote<T> {
    New(T),
    /// The same key with the same body was answered before: that answer, nothing written.
    Replayed(String),
    /// The same key with another body: nothing written (`idem_conflict`).
    Conflict,
    Refused(FlowRefused),
}

/// The caller's table of the refusals kept under the request's key: the answer to give again,
/// or none (the key stays free for the same request later).
pub type Keep = fn(&FlowRefused) -> Option<String>;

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

const ITEM_COLS: &str = "id, project, parent, level, ord, name, how_to_test, est_min, skip_at, \
                         skip_why, ruleset, extra_rules, rev";

fn item_from(r: &Row<'_>) -> rusqlite::Result<ItemRow> {
    Ok(ItemRow {
        id: r.get(0)?,
        project: r.get(1)?,
        parent: r.get(2)?,
        level: r.get(3)?,
        ord: r.get(4)?,
        name: r.get(5)?,
        how_to_test: r.get(6)?,
        est_min: r.get(7)?,
        skip_at: r.get(8)?,
        skip_why: r.get(9)?,
        ruleset: r.get(10)?,
        extra_rules: r.get(11)?,
        rev: r.get(12)?,
        tests: Vec::new(),
    })
}

fn item_in(c: &Connection, id: &str) -> rusqlite::Result<Option<ItemRow>> {
    let found = c
        .query_row(
            &format!("SELECT {ITEM_COLS} FROM items WHERE id = ?1"),
            params![id],
            item_from,
        )
        .optional()?;
    let Some(mut row) = found else {
        return Ok(None);
    };
    row.tests = lines_in(c, &row.id)?;
    Ok(Some(row))
}

/// The lines of `item`'s 怎麼試 in force, by number: each (item, n)'s last row, when active.
fn lines_in(c: &Connection, item: &str) -> rusqlite::Result<Vec<TestLine>> {
    let mut st = c.prepare(
        "SELECT t.n, t.text FROM item_tests t
         WHERE t.item = ?1 AND t.active = 1
           AND t.rowid = (SELECT MAX(q.rowid) FROM item_tests q
                          WHERE q.item = t.item AND q.n = t.n)
         ORDER BY t.n",
    )?;
    let rows = st.query_map(params![item], |r| {
        Ok(TestLine {
            n: r.get(0)?,
            text: r.get(1)?,
        })
    })?;
    rows.collect()
}

fn insert_line(
    tx: &Transaction<'_>,
    item: &str,
    n: i64,
    rev: i64,
    text: &str,
    active: bool,
    at: &str,
) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO item_tests (item, n, rev, text, active, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![item, n, rev, text, i64::from(active), at],
    )
}

/// The number the next new line of `item` takes: one past every number it ever had, a line
/// taken off too (its number stays empty).
fn next_line_in(c: &Connection, item: &str) -> rusqlite::Result<i64> {
    c.query_row(
        "SELECT COALESCE(MAX(n), 0) + 1 FROM item_tests WHERE item = ?1",
        params![item],
        |r| r.get(0),
    )
}

/// Bring `item`'s lines to `want` at `rev`: a line named by its number keeps it (a new row only
/// when its text changed), one with no number takes the next number, a line in force `want`
/// does not name is taken off (a row `active` 0). No number is given again or moved. A number
/// not in force is `LineMissing` before anything is written. `Ok`: the lines in force as one
/// text, for `items.how_to_test`.
fn write_lines(
    tx: &Transaction<'_>,
    item: &str,
    rev: i64,
    at: &str,
    want: &[TestEdit],
) -> rusqlite::Result<std::result::Result<String, FlowRefused>> {
    let now = lines_in(tx, item)?;
    let missing = want
        .iter()
        .filter_map(|w| w.n)
        .find(|n| !now.iter().any(|l| l.n == *n));
    if let Some(n) = missing {
        return Ok(Err(FlowRefused::LineMissing(n)));
    }
    let mut next = next_line_in(tx, item)?;
    for l in &now {
        match want.iter().find(|w| w.n == Some(l.n)) {
            Some(w) if w.text == l.text => {}
            Some(w) => {
                insert_line(tx, item, l.n, rev, &w.text, true, at)?;
            }
            None => {
                insert_line(tx, item, l.n, rev, &l.text, false, at)?;
            }
        }
    }
    for w in want.iter().filter(|w| w.n.is_none()) {
        insert_line(tx, item, next, rev, &w.text, true, at)?;
        next += 1;
    }
    let texts: Vec<String> = lines_in(tx, item)?.into_iter().map(|l| l.text).collect();
    Ok(Ok(texts.join("\n")))
}

/// `text` cut into lines as an edit's `how_to_test` alone: a line with the very text of a line
/// in force, not taken by an earlier one, keeps its number; any other is a new line.
fn edits_of_text(now: &[TestLine], text: &str) -> Vec<TestEdit> {
    let mut taken: Vec<i64> = Vec::new();
    test_lines(text)
        .into_iter()
        .map(|t| {
            let same = now.iter().find(|l| l.text == t && !taken.contains(&l.n));
            let n = same.map(|l| l.n);
            taken.extend(n);
            TestEdit {
                n,
                text: t.to_owned(),
            }
        })
        .collect()
}

const PARENT_OF: &str = "SELECT parent FROM items WHERE id = ?1";

/// Whether `under` is `item` or sits somewhere under it, walked up from `under` (deeper than
/// [`ITEM_LEVEL_MAX`] is no tree this file writes, and is taken as under).
fn is_under(c: &Connection, under: &str, item: &str) -> rusqlite::Result<bool> {
    let mut at = Some(under.to_owned());
    let mut steps = 0;
    while let Some(id) = at {
        if id == item || steps > ITEM_LEVEL_MAX {
            return Ok(true);
        }
        steps += 1;
        at = c
            .query_row(PARENT_OF, params![id], |r| r.get::<_, Option<String>>(0))
            .optional()?
            .flatten();
    }
    Ok(false)
}

/// How many levels sit under `item` (0: nothing does).
fn depth_under(c: &Connection, item: &str) -> rusqlite::Result<i64> {
    c.query_row(
        "WITH RECURSIVE sub(id, d) AS (
             SELECT ?1, 0
             UNION SELECT i.id, sub.d + 1 FROM items i JOIN sub ON i.parent = sub.id
                   WHERE sub.d < ?2)
         SELECT MAX(d) FROM sub",
        params![item, ITEM_LEVEL_MAX + 1],
        |r| r.get(0),
    )
}

/// The ids under `parent` (none: under the project), by place.
fn siblings_in(
    c: &Connection,
    project: &str,
    parent: Option<&str>,
) -> rusqlite::Result<Vec<String>> {
    let mut st =
        c.prepare("SELECT id FROM items WHERE project = ?1 AND parent IS ?2 ORDER BY ord, rowid")?;
    let rows = st.query_map(params![project, parent], |r| r.get::<_, String>(0))?;
    rows.collect()
}

/// Give `ids` the places 1, 2, … in their order.
fn number_places(tx: &Transaction<'_>, ids: &[String]) -> rusqlite::Result<()> {
    let mut ord: i64 = 0;
    for id in ids {
        ord += 1;
        tx.execute("UPDATE items SET ord = ?2 WHERE id = ?1", params![id, ord])?;
    }
    Ok(())
}

const TICKET_SELECT: &str = "SELECT id, project, item, kind, who, body, at FROM tickets";

fn ticket_from(r: &Row<'_>) -> rusqlite::Result<TicketRow> {
    Ok(TicketRow {
        id: r.get(0)?,
        project: r.get(1)?,
        item: r.get(2)?,
        kind: r.get(3)?,
        who: r.get(4)?,
        body: r.get(5)?,
        at: r.get(6)?,
    })
}

fn ticket_in(c: &Connection, id: &str) -> rusqlite::Result<Option<TicketRow>> {
    c.query_row(
        &format!("{TICKET_SELECT} WHERE id = ?1"),
        params![id],
        ticket_from,
    )
    .optional()
}

/// The item's latest done ticket (the one a review or a verdict is about).
fn latest_done_in(c: &Connection, item: &str) -> rusqlite::Result<Option<TicketRow>> {
    c.query_row(
        &format!("{TICKET_SELECT} WHERE item = ?1 AND kind = ?2 ORDER BY rowid DESC LIMIT 1"),
        params![item, TicketKind::Done.as_str()],
        ticket_from,
    )
    .optional()
}

fn insert_ticket(tx: &Transaction<'_>, t: &TicketRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO tickets (id, project, item, kind, who, body, at, journaled)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
        params![t.id, t.project, t.item, t.kind, t.who, t.body, t.at],
    )
}

const STEP_SELECT: &str = "SELECT id, item, from_cell, to_cell, ruleset, ruleset_version, \
                           ticket, prompt, at FROM steps";

fn step_from(r: &Row<'_>) -> rusqlite::Result<StepRow> {
    Ok(StepRow {
        id: r.get(0)?,
        item: r.get(1)?,
        from_cell: r.get(2)?,
        to_cell: r.get(3)?,
        ruleset: r.get(4)?,
        ruleset_version: r.get(5)?,
        ticket: r.get(6)?,
        prompt: r.get(7)?,
        at: r.get(8)?,
    })
}

fn step_in(c: &Connection, id: &str) -> rusqlite::Result<Option<StepRow>> {
    c.query_row(
        &format!("{STEP_SELECT} WHERE id = ?1"),
        params![id],
        step_from,
    )
    .optional()
}

/// The seats named in `role` of `item` now: each (item, role, seat)'s last row, when it is
/// active (aeb5c L3: several reviewers; a cancelled one is off the list).
fn seats_in(c: &Connection, item: &str, role: Role) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare(
        "SELECT r.seat FROM item_roles r
         WHERE r.item = ?1 AND r.role = ?2 AND r.active = 1
           AND r.rowid = (SELECT MAX(q.rowid) FROM item_roles q
                          WHERE q.item = r.item AND q.role = r.role AND q.seat = r.seat)
         ORDER BY r.rowid",
    )?;
    let rows = st.query_map(params![item, role.as_str()], |r| r.get::<_, String>(0))?;
    rows.collect()
}

/// The seat that writes `item` now (甲段其餘 §E: 「最新的寫」): of the seats named to write,
/// the one whose naming is the latest; none when no seat is named.
fn writer_in(c: &Connection, item: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT r.seat FROM item_roles r
         WHERE r.item = ?1 AND r.role = ?2 AND r.active = 1
           AND r.rowid = (SELECT MAX(w.rowid) FROM item_roles w
                          WHERE w.item = r.item AND w.role = r.role AND w.seat = r.seat)
         ORDER BY r.rowid DESC LIMIT 1",
        params![item, Role::Write.as_str()],
        |r| r.get(0),
    )
    .optional()
}

const SENDBACK_SELECT: &str = "SELECT id, project, item, done_ticket, lines, saw, writer, \
                               writer_name, told, at FROM item_sendbacks";

/// `lines` as the row keeps them: the numbers, comma-separated.
fn lines_text(lines: &[i64]) -> String {
    lines
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The numbers of a row's `lines`; a part that is not a number is left out.
fn lines_of_text(text: &str) -> Vec<i64> {
    text.split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect()
}

fn sendback_from(r: &Row<'_>) -> rusqlite::Result<SendBackRow> {
    let lines: String = r.get(4)?;
    let told: i64 = r.get(8)?;
    Ok(SendBackRow {
        id: r.get(0)?,
        project: r.get(1)?,
        item: r.get(2)?,
        done_ticket: r.get(3)?,
        lines: lines_of_text(&lines),
        saw: r.get(5)?,
        writer: r.get(6)?,
        writer_name: r.get(7)?,
        told: told != 0,
        at: r.get(9)?,
    })
}

/// The body hash and answer kept under (who, key), if any (aeb5c L1: per caller).
fn seen_in(c: &Connection, who: &str, req_key: &str) -> rusqlite::Result<Option<(String, String)>> {
    c.query_row(
        "SELECT body_sha, answer FROM requests WHERE req_key = ?2 AND who = ?1",
        params![who, req_key],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

/// The same key sent before: its first answer for the same body, `Conflict` for another.
fn replay<T>(c: &Connection, key: &ReqKey) -> rusqlite::Result<Option<Wrote<T>>> {
    Ok(match seen_in(c, &key.who, &key.req_key)? {
        None => None,
        Some((kept_sha, answer)) if kept_sha == key.body_sha => Some(Wrote::Replayed(answer)),
        Some(_) => Some(Wrote::Conflict),
    })
}

fn keep_in(tx: &Transaction<'_>, key: &ReqKey, answer: &str) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO requests (who, req_key, body_sha, answer, at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![key.who, key.req_key, key.body_sha, answer, key.at],
    )
}

/// A refusal: written under the key only when `keep` keeps it, nothing else either way.
fn refused<T>(tx: Transaction<'_>, key: &ReqKey, keep: Keep, why: FlowRefused) -> Result<Wrote<T>> {
    if let Some(answer) = keep(&why) {
        keep_in(&tx, key, &answer)?;
        tx.commit()?;
    }
    Ok(Wrote::Refused(why))
}

const MARK_SELECT: &str = "SELECT id, item, state, from_cell, to_cell, who, need, free, since_ms, \
                           at FROM resource_marks";

fn mark_from(r: &Row<'_>) -> rusqlite::Result<ResourceMark> {
    Ok(ResourceMark {
        id: r.get(0)?,
        item: r.get(1)?,
        state: r.get(2)?,
        from_cell: r.get(3)?,
        to_cell: r.get(4)?,
        who: r.get(5)?,
        need: r.get(6)?,
        free: r.get(7)?,
        since_ms: r.get(8)?,
        at: r.get(9)?,
    })
}

/// The item's last resource mark (its state now), if it has any.
fn last_mark_in(c: &Connection, item: &str) -> rusqlite::Result<Option<ResourceMark>> {
    c.query_row(
        &format!("{MARK_SELECT} WHERE item = ?1 ORDER BY rowid DESC LIMIT 1"),
        params![item],
        mark_from,
    )
    .optional()
}

const CHECK_SELECT: &str = "SELECT ticket, item, head, about, verdict, checks FROM ticket_checks";

fn check_from(r: &Row<'_>) -> rusqlite::Result<CheckRow> {
    Ok(CheckRow {
        ticket: r.get(0)?,
        item: r.get(1)?,
        head: r.get(2)?,
        about: r.get(3)?,
        verdict: r.get(4)?,
        checks: r.get(5)?,
    })
}

/// Whether `filer` may file a ticket of `kind` on `item` (1.2): a seat on the items it is named
/// on for that kind only; a review on a done there is and by another than who filed it. The
/// step machine asks it before it checks anything (3.1), the transaction again.
fn may_file_in(
    c: &Connection,
    item: &str,
    kind: TicketKind,
    filer: &Filer,
) -> rusqlite::Result<Option<FlowRefused>> {
    if let Filer::Seat(seat) = filer {
        let named = match kind {
            TicketKind::Claim | TicketKind::Done => seats_in(c, item, Role::Write)?,
            TicketKind::Review => seats_in(c, item, Role::Review)?,
            TicketKind::Verdict => Vec::new(),
        };
        if !named.contains(seat) {
            return Ok(Some(FlowRefused::NotAssigned));
        }
    }
    let who = filer.who();
    if kind == TicketKind::Review {
        match latest_done_in(c, item)? {
            None => return Ok(Some(FlowRefused::NoDoneTicket)),
            Some(d) if d.who == who => return Ok(Some(FlowRefused::ReviewerIsAuthor)),
            Some(_) => {}
        }
    }
    Ok(None)
}

/// The id of the item's last step move, if it has any.
fn last_step_in(c: &Connection, item: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT id FROM steps WHERE item = ?1 ORDER BY rowid DESC LIMIT 1",
        params![item],
        |r| r.get(0),
    )
    .optional()
}

/// Write `w` in the caller's transaction: `false` when the item's last step is no longer
/// `w.after` or a span to end no longer runs (the caller then drops the transaction).
fn move_in(tx: &Transaction<'_>, w: &StepWrite) -> Result<bool> {
    if last_step_in(tx, &w.step.item)? != w.after {
        return Ok(false);
    }
    let s = &w.step;
    tx.execute(
        "INSERT INTO steps (id, item, from_cell, to_cell, ruleset, ruleset_version, ticket,
                            prompt, at, journaled)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0)",
        params![
            s.id,
            s.item,
            s.from_cell,
            s.to_cell,
            s.ruleset,
            s.ruleset_version,
            s.ticket,
            s.prompt,
            s.at
        ],
    )?;
    Ok(chain_in(tx, &w.close, &w.open)? == SpanWrite::Done)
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
    migrate(&tx, 0)?;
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

/// An older file (its version checked by [`probe`]) brought to [`FLOW_SCHEMA`] in one
/// transaction before the writer starts: all of it, or the file as it was.
fn upgrade(c: &mut Connection) -> rusqlite::Result<()> {
    let at: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if at >= FLOW_SCHEMA {
        return Ok(());
    }
    let tx = c.transaction()?;
    migrate(&tx, at)?;
    tx.pragma_update(None, "user_version", FLOW_SCHEMA)?;
    tx.commit()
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
        upgrade(&mut conn)?;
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

    // ---- FLOW 1.2: items, tickets, roles (做法 r3 §2, §2A, §2B) ----
    //
    // Each write below runs in one transaction with its request: the same (who, key) sent
    // before is answered from `requests` and nothing is written; `answer` makes the text kept
    // for a write that is done, `keep` says which refusals are kept too.

    /// Add an item under its project (or one level under `parent`), last of its siblings; the
    /// project's `tree_rev` moves on. Its 怎麼試 is kept as its lines, numbered from 1 (blank
    /// lines left out).
    pub fn add_item(
        &self,
        it: NewItem,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ItemRow) -> String + Send + 'static,
    ) -> Result<Wrote<ItemRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let project = project_in(&tx, &it.project)?;
            if project.is_none() {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            }
            let up = match &it.parent {
                Some(p) => item_in(&tx, p)?,
                None => None,
            };
            let level = match (&it.parent, up) {
                (None, _) => 1,
                (Some(_), Some(up)) if up.project == it.project => up.level + 1,
                (Some(_), _) => return refused(tx, &key, keep, FlowRefused::ItemMissing),
            };
            if level > ITEM_LEVEL_MAX {
                return refused(tx, &key, keep, FlowRefused::TooDeep);
            }
            let ord: i64 = tx.query_row(
                "SELECT COALESCE(MAX(ord), 0) + 1 FROM items WHERE project = ?1 AND parent IS ?2",
                params![it.project, it.parent],
                |r| r.get(0),
            )?;
            let text = test_lines(&it.how_to_test).join("\n");
            tx.execute(
                &format!(
                    "INSERT INTO items ({ITEM_COLS})
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, NULL, NULL, NULL, 1)"
                ),
                params![it.id, it.project, it.parent, level, ord, it.name, text, it.est_min],
            )?;
            let lines: Vec<TestEdit> = test_lines(&text)
                .into_iter()
                .map(|t| TestEdit {
                    n: None,
                    text: t.to_owned(),
                })
                .collect();
            // new lines name no number: never LineMissing (and the item is not kept if it were)
            if write_lines(&tx, &it.id, 1, &key.at, &lines)?.is_err() {
                return Err(StoreError::Invalid("a new item's lines were refused"));
            }
            tx.execute(
                "UPDATE projects SET tree_rev = tree_rev + 1 WHERE id = ?1",
                params![it.project],
            )?;
            let row = item_in(&tx, &it.id)?.ok_or(StoreError::Invalid("item not written"))?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// Change an item if it is still at `rev` (else `Stale` with the rev now). Its lines of
    /// 怎麼試 change as [`ItemEdit`] says, written at the rev the item moves to; a number not in
    /// force is `LineMissing` and nothing changes.
    pub fn edit_item(
        &self,
        e: ItemEdit,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ItemRow) -> String + Send + 'static,
    ) -> Result<Wrote<ItemRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let found = item_in(&tx, &e.id)?;
            let (rev_now, lines_now) = match found {
                Some(row) => (row.rev, row.tests),
                None => return refused(tx, &key, keep, FlowRefused::ItemMissing),
            };
            if rev_now != e.rev {
                return refused(tx, &key, keep, FlowRefused::Stale(rev_now));
            }
            let want = match (e.tests, e.how_to_test.as_deref()) {
                (Some(t), _) => Some(t),
                (None, Some(text)) => Some(edits_of_text(&lines_now, text)),
                (None, None) => None,
            };
            let text = match want {
                None => None,
                Some(w) => match write_lines(&tx, &e.id, rev_now + 1, &key.at, &w)? {
                    Ok(t) => Some(t),
                    Err(why) => return refused(tx, &key, keep, why),
                },
            };
            tx.execute(
                "UPDATE items SET name = COALESCE(?2, name),
                                  how_to_test = COALESCE(?3, how_to_test),
                                  est_min = COALESCE(?4, est_min), rev = rev + 1
                 WHERE id = ?1",
                params![e.id, e.name, text, e.est_min],
            )?;
            let row = item_in(&tx, &e.id)?.ok_or(StoreError::Invalid("item not written"))?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// Put an item under `parent` (none: under its project) at a place among its new siblings,
    /// if the project's `tree_rev` is still the one the caller read (else `TreeStale` with the
    /// tree_rev now). In the same transaction: never under itself or anything under it
    /// (`Cycle`), never deeper than [`ITEM_LEVEL_MAX`] with what sits under it (`TooDeep`).
    /// What sits under it moves with it; both lists of siblings are placed 1, 2, … again; the
    /// tree_rev moves on. The item's own `rev` stays (its fields are as they were).
    pub fn move_item(
        &self,
        m: ItemMove,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ItemRow) -> String + Send + 'static,
    ) -> Result<Wrote<ItemRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let found = item_in(&tx, &m.id)?;
            let Some(item) = found else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            let project = project_in(&tx, &item.project)?;
            let Some(project) = project else {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            };
            if project.tree_rev != m.tree_rev {
                return refused(tx, &key, keep, FlowRefused::TreeStale(project.tree_rev));
            }
            let up = match &m.parent {
                Some(p) => item_in(&tx, p)?,
                None => None,
            };
            let level = match (&m.parent, up) {
                (None, _) => 1,
                (Some(_), Some(up)) if up.project == item.project => up.level + 1,
                (Some(_), _) => return refused(tx, &key, keep, FlowRefused::ItemMissing),
            };
            let looped = match &m.parent {
                Some(p) => is_under(&tx, p, &item.id)?,
                None => false,
            };
            if looped {
                return refused(tx, &key, keep, FlowRefused::Cycle);
            }
            if level + depth_under(&tx, &item.id)? > ITEM_LEVEL_MAX {
                return refused(tx, &key, keep, FlowRefused::TooDeep);
            }
            tx.execute(
                "UPDATE items SET parent = ?2, level = ?3 WHERE id = ?1",
                params![item.id, m.parent, level],
            )?;
            tx.execute(
                "WITH RECURSIVE sub(id) AS (
                     SELECT id FROM items WHERE parent = ?1
                     UNION SELECT i.id FROM items i JOIN sub ON i.parent = sub.id)
                 UPDATE items SET level = level + ?2 WHERE id IN (SELECT id FROM sub)",
                params![item.id, level - item.level],
            )?;
            let mut sibs = siblings_in(&tx, &item.project, m.parent.as_deref())?;
            sibs.retain(|s| *s != item.id);
            let place = usize::try_from(m.position.saturating_sub(1)).unwrap_or(0);
            sibs.insert(place.min(sibs.len()), item.id.clone());
            number_places(&tx, &sibs)?;
            if item.parent != m.parent {
                let old = siblings_in(&tx, &item.project, item.parent.as_deref())?;
                number_places(&tx, &old)?;
            }
            tx.execute(
                "UPDATE projects SET tree_rev = tree_rev + 1 WHERE id = ?1",
                params![item.project],
            )?;
            let row = item_in(&tx, &item.id)?.ok_or(StoreError::Invalid("item not written"))?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// Put an item aside (先不做) if it is still at `rev`: `skip_at` the request's time,
    /// `skip_why` the person's reason, the rev moves on. The item is never deleted and nothing
    /// under it changes; one put aside already is `AlreadySkipped` (no way back in this part:
    /// 做法 r2 §A says time and reason only).
    pub fn skip_item(
        &self,
        s: ItemSkip,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ItemRow) -> String + Send + 'static,
    ) -> Result<Wrote<ItemRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let found = item_in(&tx, &s.id)?;
            let Some(now) = found else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            if now.rev != s.rev {
                return refused(tx, &key, keep, FlowRefused::Stale(now.rev));
            }
            if now.skip_at.is_some() {
                return refused(tx, &key, keep, FlowRefused::AlreadySkipped);
            }
            tx.execute(
                "UPDATE items SET skip_at = ?2, skip_why = ?3, rev = rev + 1 WHERE id = ?1",
                params![s.id, key.at, s.why],
            )?;
            let row = item_in(&tx, &s.id)?.ok_or(StoreError::Invalid("item not written"))?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// File a claim, done or review ticket (`journaled` 0). A seat files a claim or a done only
    /// on an item it is named to write, a review only on one it is named to review, never a
    /// verdict (`NotAssigned`); a review needs a done ticket and is not by its author
    /// (`ReviewerIsAuthor`: seat ids compared, so it guards against the flow's own mistakes,
    /// not an AI that comes back as another seat; 做法 r3 §2B, R24).
    pub fn file_ticket(
        &self,
        t: NewTicket,
        filer: Filer,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&TicketRow) -> String + Send + 'static,
    ) -> Result<Wrote<TicketRow>> {
        self.file_ticket_need(t, filer, None, key, keep, answer)
    }

    /// [`FlowDb::file_ticket`] with the bytes of disk space a claim says its task needs
    /// (version 4, 甲段其餘 §C): written in `item_needs` in the ticket's own transaction, so a
    /// claim is never kept without the need it named. `need` on another kind is not written.
    pub fn file_ticket_need(
        &self,
        t: NewTicket,
        filer: Filer,
        need: Option<i64>,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&TicketRow) -> String + Send + 'static,
    ) -> Result<Wrote<TicketRow>> {
        let extra = TicketExtra {
            need,
            ..TicketExtra::default()
        };
        self.file_ticket_with(t, filer, extra, key, keep, answer)
    }

    /// [`FlowDb::file_ticket`] with what the ticket brings ([`TicketExtra`], version 6, 3.1):
    /// the claim's need, AIB's own checks (`ticket_checks`) and the step move it makes with its
    /// spans, all in the ticket's transaction. A step planned on a last step or a span that
    /// changed meanwhile is [`FlowRefused::StepMoved`] and nothing is written.
    pub fn file_ticket_with(
        &self,
        t: NewTicket,
        filer: Filer,
        extra: TicketExtra,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&TicketRow) -> String + Send + 'static,
    ) -> Result<Wrote<TicketRow>> {
        let need = extra.need;
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let found = item_in(&tx, &t.item)?;
            let Some(item) = found else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            if let Some(r) = may_file_in(&tx, &item.id, t.kind, &filer)? {
                return refused(tx, &key, keep, r);
            }
            let who = filer.who().to_owned();
            let row = TicketRow {
                id: t.id,
                project: item.project,
                item: item.id,
                kind: t.kind.as_str().to_owned(),
                who,
                body: t.body,
                at: t.at,
            };
            insert_ticket(&tx, &row)?;
            if let (TicketKind::Claim, Some(bytes)) = (t.kind, need) {
                tx.execute(
                    "INSERT INTO item_needs (ticket, item, bytes, at) VALUES (?1, ?2, ?3, ?4)",
                    params![row.id, row.item, bytes, row.at],
                )?;
            }
            if let Some(ch) = &extra.check {
                tx.execute(
                    "INSERT INTO ticket_checks (ticket, item, head, about, verdict, checks, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![row.id, row.item, ch.head, ch.about, ch.verdict, ch.checks, row.at],
                )?;
            }
            if let Some(w) = &extra.step {
                if !move_in(&tx, w)? {
                    return refused(tx, &key, keep, FlowRefused::StepMoved);
                }
            }
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// The person's verdict (`kind` verdict, by [`PERSON`]) on the item's latest done ticket,
    /// which must still be `done_id`, the one the owner's window named: a done ticket filed
    /// since is `DoneChanged` and nothing is written (做法 r3 §2A, afb95 M1).
    pub fn verdict(
        &self,
        t: NewTicket,
        done_id: String,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&TicketRow) -> String + Send + 'static,
    ) -> Result<Wrote<TicketRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let found = item_in(&tx, &t.item)?;
            let Some(item) = found else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            let done = latest_done_in(&tx, &item.id)?;
            match done {
                None => return refused(tx, &key, keep, FlowRefused::NoDoneTicket),
                Some(d) if d.id != done_id => {
                    return refused(tx, &key, keep, FlowRefused::DoneChanged)
                }
                Some(_) => {}
            }
            let row = TicketRow {
                id: t.id,
                project: item.project,
                item: item.id,
                kind: TicketKind::Verdict.as_str().to_owned(),
                who: PERSON.to_owned(),
                body: t.body,
                at: t.at,
            };
            insert_ticket(&tx, &row)?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// The person's 「不對」 (甲段其餘 §E): the verdict `not_ok` on `done_id`, which must still be
    /// the item's latest done ticket (`DoneChanged`), and its `item_sendbacks` row in the same
    /// transaction. Each line named must be a line of 怎麼試 in force now (`LineMissing` with the
    /// first that is not); nothing is written then.
    pub fn send_back(
        &self,
        t: NewTicket,
        done_id: String,
        back: NewSendBack,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&SentBack) -> String + Send + 'static,
    ) -> Result<Wrote<SentBack>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let found = item_in(&tx, &t.item)?;
            let Some(item) = found else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            let done = latest_done_in(&tx, &item.id)?;
            match done {
                None => return refused(tx, &key, keep, FlowRefused::NoDoneTicket),
                Some(d) if d.id != done_id => {
                    return refused(tx, &key, keep, FlowRefused::DoneChanged)
                }
                Some(_) => {}
            }
            let missing = back
                .lines
                .iter()
                .find(|n| !item.tests.iter().any(|l| l.n == **n));
            if let Some(n) = missing {
                return refused(tx, &key, keep, FlowRefused::LineMissing(*n));
            }
            let ticket = TicketRow {
                id: t.id,
                project: item.project,
                item: item.id,
                kind: TicketKind::Verdict.as_str().to_owned(),
                who: PERSON.to_owned(),
                body: t.body,
                at: t.at,
            };
            insert_ticket(&tx, &ticket)?;
            let row = SendBackRow {
                id: ticket.id.clone(),
                project: ticket.project.clone(),
                item: ticket.item.clone(),
                done_ticket: done_id,
                lines: back.lines,
                saw: back.saw,
                writer: back.writer,
                writer_name: back.writer_name,
                told: back.told,
                at: ticket.at.clone(),
            };
            tx.execute(
                "INSERT INTO item_sendbacks (id, project, item, done_ticket, lines, saw, writer,
                                             writer_name, told, at, journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0)",
                params![
                    row.id,
                    row.project,
                    row.item,
                    row.done_ticket,
                    lines_text(&row.lines),
                    row.saw,
                    row.writer,
                    row.writer_name,
                    i64::from(row.told),
                    row.at
                ],
            )?;
            let sent = SentBack { ticket, back: row };
            keep_in(&tx, &key, &answer(&sent))?;
            tx.commit()?;
            Ok(Wrote::New(sent))
        })
    }

    /// Name a seat in a role of an item, or take it off (`active` false); a seat is never
    /// named to review what it writes or to write what it reviews (`ReviewerIsWriter`).
    pub fn assign(
        &self,
        r: NewRole,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&RoleRow) -> String + Send + 'static,
    ) -> Result<Wrote<RoleRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let found = item_in(&tx, &r.item)?;
            if found.is_none() {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            }
            let other = match r.role {
                Role::Write => Role::Review,
                Role::Review => Role::Write,
            };
            let clash = r.active && seats_in(&tx, &r.item, other)?.contains(&r.seat);
            if clash {
                return refused(tx, &key, keep, FlowRefused::ReviewerIsWriter);
            }
            let row = RoleRow {
                id: r.id,
                item: r.item,
                role: r.role.as_str().to_owned(),
                seat: r.seat,
                active: r.active,
                set_by: r.set_by,
                at: r.at,
            };
            tx.execute(
                "INSERT INTO item_roles (id, item, role, seat, active, set_by, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    row.id,
                    row.item,
                    row.role,
                    row.seat,
                    i64::from(row.active),
                    row.set_by,
                    row.at
                ],
            )?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// Keep `answer` under the request's key and write nothing else (an answer aibd decided
    /// before any row). The same key again: the first answer, or `Conflict`.
    pub fn keep_answer(&self, key: ReqKey, answer: String) -> Result<Wrote<()>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            keep_in(&tx, &key, &answer)?;
            tx.commit()?;
            Ok(Wrote::New(()))
        })
    }

    /// The body hash and answer kept under (who, key), if that request was answered.
    pub fn request(&self, who: &str, req_key: &str) -> Result<Option<(String, String)>> {
        let c = self.read()?;
        Ok(seen_in(&c, who, req_key)?)
    }

    pub fn item(&self, id: &str) -> Result<Option<ItemRow>> {
        let c = self.read()?;
        Ok(item_in(&c, id)?)
    }

    /// A project and every item of it with its lines, read in one transaction (the tree_rev
    /// and the items are of the same moment); none for no such project.
    pub fn tree(&self, project: &str) -> Result<Option<Tree>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let Some(p) = project_in(&tx, project)? else {
            return Ok(None);
        };
        let mut st = tx.prepare(&format!(
            "SELECT {ITEM_COLS} FROM items WHERE project = ?1 ORDER BY level, parent, ord, rowid"
        ))?;
        let rows = st.query_map(params![project], item_from)?;
        let mut items = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        for it in &mut items {
            it.tests = lines_in(&tx, &it.id)?;
        }
        Ok(Some(Tree { project: p, items }))
    }

    /// An item's tickets in the order filed.
    pub fn tickets_of(&self, item: &str) -> Result<Vec<TicketRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{TICKET_SELECT} WHERE item = ?1 ORDER BY rowid"))?;
        let rows = st.query_map(params![item], ticket_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn ticket(&self, id: &str) -> Result<Option<TicketRow>> {
        let c = self.read()?;
        Ok(ticket_in(&c, id)?)
    }

    /// The item's latest done ticket.
    pub fn latest_done(&self, item: &str) -> Result<Option<TicketRow>> {
        let c = self.read()?;
        Ok(latest_done_in(&c, item)?)
    }

    /// An item's step moves in the order written.
    pub fn steps_of(&self, item: &str) -> Result<Vec<StepRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{STEP_SELECT} WHERE item = ?1 ORDER BY rowid"))?;
        let rows = st.query_map(params![item], step_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn step(&self, id: &str) -> Result<Option<StepRow>> {
        let c = self.read()?;
        Ok(step_in(&c, id)?)
    }

    /// The seats named in `role` of `item` now.
    pub fn seats(&self, item: &str, role: Role) -> Result<Vec<String>> {
        let c = self.read()?;
        Ok(seats_in(&c, item, role)?)
    }

    /// The seat that writes `item` now: the latest one named to write (甲段其餘 §E).
    pub fn writer(&self, item: &str) -> Result<Option<String>> {
        let c = self.read()?;
        Ok(writer_in(&c, item)?)
    }

    // ---- 甲段其餘 §E (6.1): the person's 「不對」 ----

    /// One 「不對」 by its verdict ticket's id.
    pub fn sendback(&self, id: &str) -> Result<Option<SendBackRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{SENDBACK_SELECT} WHERE id = ?1"),
            params![id],
            sendback_from,
        )
        .optional()?)
    }

    /// The item's last 「不對」, if any.
    pub fn last_sendback(&self, item: &str) -> Result<Option<SendBackRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{SENDBACK_SELECT} WHERE item = ?1 ORDER BY rowid DESC LIMIT 1"),
            params![item],
            sendback_from,
        )
        .optional()?)
    }

    // ---- 3.1: AIB's own checks of a ticket, and a step move with its spans ----

    /// What AIB filled in on the item's tickets, in the order filed.
    pub fn checks_of(&self, item: &str) -> Result<Vec<CheckRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{CHECK_SELECT} WHERE item = ?1 ORDER BY rowid"))?;
        let rows = st.query_map(params![item], check_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// What AIB filled in on the ticket `ticket`, if anything.
    pub fn check(&self, ticket: &str) -> Result<Option<CheckRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{CHECK_SELECT} WHERE ticket = ?1"),
            params![ticket],
            check_from,
        )
        .optional()?)
    }

    /// Whether `filer` may file a ticket of `kind` on `item` now (`None`: it may), as the
    /// ticket's own transaction will ask again.
    pub fn may_file(
        &self,
        item: &str,
        kind: TicketKind,
        filer: &Filer,
    ) -> Result<Option<FlowRefused>> {
        let c = self.read()?;
        Ok(may_file_in(&c, item, kind, filer)?)
    }

    /// The item's last step move, if it has any.
    pub fn last_step(&self, item: &str) -> Result<Option<StepRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{STEP_SELECT} WHERE item = ?1 ORDER BY rowid DESC LIMIT 1"),
            params![item],
            step_from,
        )
        .optional()?)
    }

    /// A step move that rests on no new ticket (a held step going on, 3.4.0; a review's
    /// send-back is the review's own): all of it, or (`false`) none, as [`StepWrite`] says.
    pub fn move_step(&self, w: StepWrite) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if !move_in(&tx, &w)? {
                return Ok(false);
            }
            tx.commit()?;
            Ok(true)
        })
    }

    // ---- 甲段其餘 §C (3.4.0): disk space a task needs, and the tasks held for it ----

    /// The bytes the item's last claim with a need says it needs; none when no claim named one.
    pub fn need_of(&self, item: &str) -> Result<Option<i64>> {
        let c = self.read()?;
        Ok(c.query_row(
            "SELECT bytes FROM item_needs WHERE item = ?1 ORDER BY rowid DESC LIMIT 1",
            params![item],
            |r| r.get(0),
        )
        .optional()?)
    }

    /// The item's last resource mark: its state now (none: never held).
    pub fn last_mark(&self, item: &str) -> Result<Option<ResourceMark>> {
        let c = self.read()?;
        Ok(last_mark_in(&c, item)?)
    }

    /// Every task waiting for space now (its last mark is [`MARK_WAITING`]), oldest wait first.
    pub fn waiting_marks(&self) -> Result<Vec<ResourceMark>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{MARK_SELECT} m WHERE m.state = ?1
               AND m.rowid = (SELECT MAX(q.rowid) FROM resource_marks q WHERE q.item = m.item)
             ORDER BY m.since_ms, m.rowid"
        ))?;
        let rows = st.query_map(params![MARK_WAITING], mark_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Add `m` as the item's state now, only while its last mark is still `after` (the id the
    /// caller read; none: it had none). `false`: another write came first, nothing written.
    pub fn add_mark(&self, m: ResourceMark, after: Option<String>) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction()?;
            let last = last_mark_in(&tx, &m.item)?.map(|l| l.id);
            if last != after {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO resource_marks (id, item, state, from_cell, to_cell, who, need,
                                             free, since_ms, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    m.id,
                    m.item,
                    m.state,
                    m.from_cell,
                    m.to_cell,
                    m.who,
                    m.need,
                    m.free,
                    m.since_ms,
                    m.at
                ],
            )?;
            tx.commit()?;
            Ok(true)
        })
    }
}

// ---- version 12: proposals and estimates (3.3.5), and what the tree reads (3.3.1, 3.3.6) ----

/// The verdict 對 as a verdict ticket's body says it (`dev_flow_api::VERDICT_OK`, a test holds
/// them the same).
pub const VERDICT_PASS: &str = "ok";

const PROPOSAL_SELECT: &str =
    "SELECT id, rev, project, parent, name, how_to_test, who, at FROM proposals";
const ESTIMATE_SELECT: &str =
    "SELECT id, proposal, proposal_rev, minutes, why, who, at FROM estimates";

fn proposal_from(r: &Row<'_>) -> rusqlite::Result<ProposalRow> {
    Ok(ProposalRow {
        id: r.get(0)?,
        rev: r.get(1)?,
        project: r.get(2)?,
        parent: r.get(3)?,
        name: r.get(4)?,
        how_to_test: r.get(5)?,
        who: r.get(6)?,
        at: r.get(7)?,
        estimate: None,
        accepted: None,
    })
}

fn estimate_from(r: &Row<'_>) -> rusqlite::Result<EstimateRow> {
    Ok(EstimateRow {
        id: r.get(0)?,
        proposal: r.get(1)?,
        proposal_rev: r.get(2)?,
        minutes: r.get(3)?,
        why: r.get(4)?,
        who: r.get(5)?,
        at: r.get(6)?,
    })
}

/// A proposal at its latest rev, with its latest estimate and the item it became (if any).
fn proposal_in(c: &Connection, id: &str) -> rusqlite::Result<Option<ProposalRow>> {
    let found = c
        .query_row(
            &format!("{PROPOSAL_SELECT} WHERE id = ?1 ORDER BY rev DESC LIMIT 1"),
            params![id],
            proposal_from,
        )
        .optional()?;
    let Some(mut row) = found else {
        return Ok(None);
    };
    row.estimate = c
        .query_row(
            &format!("{ESTIMATE_SELECT} WHERE proposal = ?1 ORDER BY rowid DESC LIMIT 1"),
            params![id],
            estimate_from,
        )
        .optional()?;
    let item = item_of_proposal(id);
    row.accepted = c
        .query_row(
            "SELECT id FROM items WHERE id = ?1",
            params![item],
            |r| r.get(0),
        )
        .optional()?;
    Ok(Some(row))
}

fn insert_proposal(tx: &Transaction<'_>, r: &ProposalRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO proposals (id, rev, project, parent, name, how_to_test, who, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![r.id, r.rev, r.project, r.parent, r.name, r.how_to_test, r.who, r.at],
    )
}

/// Whether the person accepted `item`: its last verdict, filed after its latest done ticket,
/// is 對; or every item under it not put aside is (at least one). A body that is not JSON is
/// no 對.
fn done_in(c: &Connection, item: &str) -> rusqlite::Result<bool> {
    let (verdict, done) = (TicketKind::Verdict.as_str(), TicketKind::Done.as_str());
    let said: Option<String> = c
        .query_row(
            "SELECT CASE WHEN json_valid(body) THEN json_extract(body, '$.verdict') END
             FROM tickets
             WHERE item = ?1 AND kind = ?2
               AND rowid > (SELECT COALESCE(MAX(rowid), 0) FROM tickets
                            WHERE item = ?1 AND kind = ?3)
             ORDER BY rowid DESC LIMIT 1",
            params![item, verdict, done],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten();
    if said.as_deref() == Some(VERDICT_PASS) {
        return Ok(true);
    }
    let kids: Vec<String> = {
        let mut st = c.prepare("SELECT id FROM items WHERE parent = ?1 AND skip_at IS NULL")?;
        let rows = st.query_map(params![item], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    if kids.is_empty() {
        return Ok(false);
    }
    for k in &kids {
        if !done_in(c, k)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Why a task may not be proposed (or accepted) under `parent` now: not a small item, put
/// aside, or accepted already (3.3.5: back to the discussion to add more).
fn proposable(c: &Connection, parent: &ItemRow) -> rusqlite::Result<Option<FlowRefused>> {
    if parent.level != 1 {
        return Ok(Some(FlowRefused::NotSmallItem));
    }
    if parent.skip_at.is_some() {
        return Ok(Some(FlowRefused::AlreadySkipped));
    }
    if done_in(c, &parent.id)? {
        return Ok(Some(FlowRefused::ItemDone));
    }
    Ok(None)
}

impl FlowDb {
    /// Propose a task under the small item `p.parent` (3.3.5), rev 1, in the parent's project.
    /// Nothing is added to `items`: a proposal is no task until it is accepted.
    pub fn propose(
        &self,
        p: NewProposal,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ProposalRow) -> String + Send + 'static,
    ) -> Result<Wrote<ProposalRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(parent) = item_in(&tx, &p.parent)? else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            if let Some(why) = proposable(&tx, &parent)? {
                return refused(tx, &key, keep, why);
            }
            let row = ProposalRow {
                id: p.id,
                rev: 1,
                project: parent.project,
                parent: parent.id,
                name: p.name,
                how_to_test: test_lines(&p.how_to_test).join("\n"),
                who: p.who,
                at: key.at.clone(),
                estimate: None,
                accepted: None,
            };
            insert_proposal(&tx, &row)?;
            let row = proposal_in(&tx, &row.id)?.ok_or(StoreError::Invalid("not proposed"))?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// Change a proposal's words if it is still at `e.rev` (else `Stale` with the rev now): a
    /// new row at the next rev, so an estimate of the old words no longer counts.
    pub fn edit_proposal(
        &self,
        e: ProposalEdit,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ProposalRow) -> String + Send + 'static,
    ) -> Result<Wrote<ProposalRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(now) = proposal_in(&tx, &e.id)? else {
                return refused(tx, &key, keep, FlowRefused::ProposalMissing);
            };
            if now.accepted.is_some() {
                return refused(tx, &key, keep, FlowRefused::AlreadyAccepted);
            }
            if now.rev != e.rev {
                return refused(tx, &key, keep, FlowRefused::Stale(now.rev));
            }
            let Some(parent) = item_in(&tx, &now.parent)? else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            if let Some(why) = proposable(&tx, &parent)? {
                return refused(tx, &key, keep, why);
            }
            let row = ProposalRow {
                rev: now.rev + 1,
                name: e.name,
                how_to_test: test_lines(&e.how_to_test).join("\n"),
                who: e.who,
                at: key.at.clone(),
                estimate: None,
                accepted: None,
                ..now
            };
            insert_proposal(&tx, &row)?;
            let row = proposal_in(&tx, &row.id)?.ok_or(StoreError::Invalid("not changed"))?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// The minutes a seat gives one rev of a proposal: only a seat named to write the small
    /// item it is under (`NotAssigned`), only for the rev it has now (`Stale`).
    pub fn estimate(
        &self,
        e: NewEstimate,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&EstimateRow) -> String + Send + 'static,
    ) -> Result<Wrote<EstimateRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(now) = proposal_in(&tx, &e.proposal)? else {
                return refused(tx, &key, keep, FlowRefused::ProposalMissing);
            };
            if !seats_in(&tx, &now.parent, Role::Write)?.contains(&e.who) {
                return refused(tx, &key, keep, FlowRefused::NotAssigned);
            }
            if now.accepted.is_some() {
                return refused(tx, &key, keep, FlowRefused::AlreadyAccepted);
            }
            if now.rev != e.proposal_rev {
                return refused(tx, &key, keep, FlowRefused::Stale(now.rev));
            }
            let row = EstimateRow {
                id: e.id,
                proposal: e.proposal,
                proposal_rev: e.proposal_rev,
                minutes: e.minutes,
                why: e.why,
                who: e.who,
                at: key.at.clone(),
            };
            tx.execute(
                "INSERT INTO estimates (id, proposal, proposal_rev, minutes, why, who, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    row.id,
                    row.proposal,
                    row.proposal_rev,
                    row.minutes,
                    row.why,
                    row.who,
                    row.at
                ],
            )?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// The person's accept (3.3.5, after the owner's window): only now is the task written to
    /// `items`, under its small item, last of its siblings, with the estimate's minutes, and
    /// the project's `tree_rev` moves on. Refused, nothing written: another rev (`Stale`), no
    /// estimate of these words or not the one the window showed (`NotEstimated`), accepted
    /// before (`AlreadyAccepted`), the small item put aside or accepted since.
    pub fn accept_proposal(
        &self,
        a: ProposalAccept,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ItemRow) -> String + Send + 'static,
    ) -> Result<Wrote<ItemRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(now) = proposal_in(&tx, &a.proposal)? else {
                return refused(tx, &key, keep, FlowRefused::ProposalMissing);
            };
            if now.accepted.is_some() {
                return refused(tx, &key, keep, FlowRefused::AlreadyAccepted);
            }
            if now.rev != a.rev {
                return refused(tx, &key, keep, FlowRefused::Stale(now.rev));
            }
            let shown = now.estimate.as_ref().filter(|e| e.id == a.estimate);
            // afb95 N2: an estimate counts while its seat still writes the small item
            let writes = seats_in(&tx, &now.parent, Role::Write)?;
            let shown = shown.filter(|e| writes.contains(&e.who));
            let Some(minutes) = shown.filter(|_| now.estimated()).map(|e| e.minutes) else {
                return refused(tx, &key, keep, FlowRefused::NotEstimated);
            };
            let Some(parent) = item_in(&tx, &now.parent)? else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            if let Some(why) = proposable(&tx, &parent)? {
                return refused(tx, &key, keep, why);
            }
            let id = item_of_proposal(&now.id);
            let ord: i64 = tx.query_row(
                "SELECT COALESCE(MAX(ord), 0) + 1 FROM items WHERE parent = ?1",
                params![parent.id],
                |r| r.get(0),
            )?;
            tx.execute(
                &format!(
                    "INSERT INTO items ({ITEM_COLS}) VALUES
                     (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, NULL, NULL, NULL, 1)"
                ),
                params![
                    id,
                    parent.project,
                    parent.id,
                    parent.level + 1,
                    ord,
                    now.name,
                    now.how_to_test,
                    minutes
                ],
            )?;
            let lines: Vec<TestEdit> = test_lines(&now.how_to_test)
                .into_iter()
                .map(|t| TestEdit {
                    n: None,
                    text: t.to_owned(),
                })
                .collect();
            if write_lines(&tx, &id, 1, &key.at, &lines)?.is_err() {
                return Err(StoreError::Invalid("an accepted task's lines were refused"));
            }
            tx.execute(
                "UPDATE projects SET tree_rev = tree_rev + 1
                 WHERE id = (SELECT project FROM items WHERE id = ?1)",
                params![id],
            )?;
            let row = item_in(&tx, &id)?.ok_or(StoreError::Invalid("task not written"))?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// One proposal at its latest rev.
    pub fn proposal(&self, id: &str) -> Result<Option<ProposalRow>> {
        let c = self.read()?;
        Ok(proposal_in(&c, id)?)
    }

    /// A project's proposals at their latest revs, in the order first proposed.
    pub fn proposals_of(&self, project: &str) -> Result<Vec<ProposalRow>> {
        let c = self.read()?;
        let ids: Vec<String> = {
            let mut st = c.prepare(
                "SELECT id FROM proposals WHERE project = ?1 GROUP BY id ORDER BY MIN(rowid)",
            )?;
            let rows = st.query_map(params![project], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.extend(proposal_in(&c, &id)?);
        }
        Ok(out)
    }

    /// Whether the person accepted `item` (see [`done_in`]).
    pub fn done(&self, item: &str) -> Result<bool> {
        let c = self.read()?;
        Ok(done_in(&c, item)?)
    }

    /// When a step of any item of `project` last moved; none: no step yet (3.3.6 最後更新).
    pub fn last_step_at(&self, project: &str) -> Result<Option<String>> {
        let c = self.read()?;
        let at: Option<String> = c.query_row(
            "SELECT MAX(s.at) FROM steps s JOIN items i ON i.id = s.item WHERE i.project = ?1",
            params![project],
            |r| r.get(0),
        )?;
        Ok(at)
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

    // ---- FLOW 1.2: items, tickets, roles ----

    fn key(k: &str, sha: &str) -> ReqKey {
        ReqKey {
            who: "page:1".into(),
            req_key: k.into(),
            body_sha: sha.into(),
            at: "2026-12-11T09:00:00.000Z".into(),
        }
    }

    /// The refusals these tests keep under their key: a review by its author and a stale rev.
    fn keep(r: &FlowRefused) -> Option<String> {
        match r {
            FlowRefused::ReviewerIsAuthor => Some("author".into()),
            FlowRefused::Stale(rev) => Some(format!("stale {rev}")),
            FlowRefused::ProjectMissing
            | FlowRefused::ItemMissing
            | FlowRefused::TooDeep
            | FlowRefused::NotAssigned
            | FlowRefused::NoDoneTicket
            | FlowRefused::ReviewerIsWriter
            | FlowRefused::DoneChanged
            | FlowRefused::TreeStale(_)
            | FlowRefused::Cycle
            | FlowRefused::AlreadySkipped
            | FlowRefused::LineMissing(_)
            | FlowRefused::StepMoved
            | FlowRefused::ItemDone
            | FlowRefused::NotSmallItem
            | FlowRefused::ProposalMissing
            | FlowRefused::AlreadyAccepted
            | FlowRefused::NotEstimated => None,
        }
    }

    fn new_item(id: &str, parent: Option<&str>) -> NewItem {
        NewItem {
            id: id.into(),
            project: "p1".into(),
            parent: parent.map(Into::into),
            name: id.into(),
            how_to_test: "1. it runs".into(),
            est_min: None,
        }
    }

    fn add(db: &FlowDb, it: NewItem) -> Wrote<ItemRow> {
        let k = key(&it.id, &it.id);
        db.add_item(it, k, keep, |r| r.id.clone()).expect("add")
    }

    fn added(w: Wrote<ItemRow>) -> ItemRow {
        match w {
            Wrote::New(row) => row,
            other => panic!("not added: {other:?}"),
        }
    }

    fn with_item(db: &FlowDb) {
        db.create_project(project("p1"), request("kp", "hp"))
            .expect("project");
        added(add(db, new_item("i1", None)));
    }

    fn role(db: &FlowDb, id: &str, role: Role, seat: &str, active: bool) -> Wrote<RoleRow> {
        let r = NewRole {
            id: id.into(),
            item: "i1".into(),
            role,
            seat: seat.into(),
            active,
            set_by: "page:1".into(),
            at: "t".into(),
        };
        db.assign(r, key(id, id), keep, |r| r.id.clone())
            .expect("assign")
    }

    fn file(db: &FlowDb, id: &str, kind: TicketKind, by: Filer) -> Wrote<TicketRow> {
        let t = NewTicket {
            id: id.into(),
            item: "i1".into(),
            kind,
            body: format!("{id} body"),
            at: "t".into(),
        };
        db.file_ticket(t, by, key(id, id), keep, |r| r.id.clone())
            .expect("file")
    }

    fn seat(s: &str) -> Filer {
        Filer::Seat(s.into())
    }

    // 23 (1.2 §2B) a version 1 file opens as version 2, item_roles and its triggers made, the
    // rows it had kept
    #[test]
    fn a_version_1_file_is_brought_to_version_2_with_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(
            "DROP TRIGGER item_roles_no_update; DROP TRIGGER item_roles_no_delete;
             DROP TRIGGER item_roles_no_reuse; DROP TABLE item_roles;
             DROP TRIGGER item_tests_no_update; DROP TRIGGER item_tests_no_delete;
             DROP TRIGGER item_tests_no_reuse; DROP TABLE item_tests;
             PRAGMA user_version = 1;",
        )
        .expect("back to version 1");
        c.execute_batch(DROP_V4).expect("no version 4 tables");
        c.execute_batch(DROP_V6).expect("no version 6 table");
        c.execute_batch(DROP_V12).expect("no version 12 tables");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "item_roles"), ROLE_COLS);
        let reuse = trigger_sql(&c, "item_roles_no_reuse");
        assert!(reuse.contains("append_only"), "reason: no_reuse_trigger");
        assert_eq!(db.projects().expect("list").len(), 1, "reason: rows_lost");
    }

    // 24 (1.2 §2B) a role row is never changed, deleted or replaced
    #[test]
    fn item_roles_are_only_added() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let _db = open_at(&p);
        let c = raw(&p);
        c.execute(
            "INSERT INTO item_roles (id, item, role, seat, active, set_by, at)
             VALUES ('r1', 'i1', 'write', 'seat_a', 1, 'page:1', 'now')",
            [],
        )
        .expect("role");
        assert!(refused(
            c.execute("UPDATE item_roles SET seat = 'seat_b'", [])
        ));
        assert!(refused(c.execute("UPDATE item_roles SET active = 0", [])));
        assert!(refused(c.execute("DELETE FROM item_roles", [])));
        assert!(refused(c.execute(
            "INSERT OR REPLACE INTO item_roles (id, item, role, seat, active, set_by, at)
             VALUES ('r1', 'i1', 'write', 'seat_b', 1, 'page:1', 'now')",
            []
        )));
    }

    // 25 (aeb5c L3) several reviewers; a cancelled one is off the list until named again; a
    // writer is not named a reviewer
    #[test]
    fn the_roles_in_force_are_each_seats_last_row() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let w = role(&db, "r1", Role::Write, "seat_a", true);
        assert!(matches!(w, Wrote::New(_)));
        role(&db, "r2", Role::Review, "seat_b", true);
        role(&db, "r3", Role::Review, "seat_c", true);
        let review = || db.seats("i1", Role::Review).expect("seats");
        assert_eq!(review(), ["seat_b", "seat_c"]);
        role(&db, "r4", Role::Review, "seat_c", false);
        assert_eq!(review(), ["seat_b"], "reason: cancel_ignored");
        role(&db, "r5", Role::Review, "seat_c", true);
        assert_eq!(review(), ["seat_b", "seat_c"]);
        let clash = role(&db, "r6", Role::Review, "seat_a", true);
        assert_eq!(
            clash,
            Wrote::Refused(FlowRefused::ReviewerIsWriter),
            "reason: writer_reviews"
        );
        assert_eq!(db.seats("i1", Role::Write).expect("seats"), ["seat_a"]);
    }

    // 26 (1.2 §2B) a seat files claim / done on what it writes and a review on what it
    // reviews, no verdict; a review needs a done and is not by its author
    #[test]
    fn a_seat_files_only_in_its_role_and_never_reviews_its_own_done() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        role(&db, "r1", Role::Write, "seat_a", true);
        role(&db, "r2", Role::Review, "seat_b", true);
        let not = Wrote::Refused(FlowRefused::NotAssigned);
        let other = file(&db, "t0", TicketKind::Claim, seat("seat_b"));
        assert_eq!(other, not, "reason: a_reviewer_claims");
        let claim = file(&db, "t1", TicketKind::Claim, seat("seat_a"));
        assert!(matches!(claim, Wrote::New(_)), "reason: own_claim_refused");
        let early = file(&db, "t2", TicketKind::Review, seat("seat_b"));
        assert_eq!(early, Wrote::Refused(FlowRefused::NoDoneTicket));
        let done = file(&db, "t3", TicketKind::Done, seat("seat_a"));
        assert!(matches!(done, Wrote::New(_)));
        assert_eq!(file(&db, "t4", TicketKind::Review, seat("seat_a")), not);
        let verdict = file(&db, "t5", TicketKind::Verdict, seat("seat_a"));
        assert_eq!(verdict, not, "reason: a_seat_gives_a_verdict");
        let review = file(&db, "t6", TicketKind::Review, seat("seat_b"));
        assert!(matches!(review, Wrote::New(_)));
        // the writer taken off and named a reviewer: its own done is still its own
        role(&db, "r3", Role::Write, "seat_a", false);
        role(&db, "r4", Role::Review, "seat_a", true);
        let own = file(&db, "t7", TicketKind::Review, seat("seat_a"));
        assert_eq!(own, Wrote::Refused(FlowRefused::ReviewerIsAuthor));
        let kinds: Vec<String> = db
            .tickets_of("i1")
            .expect("tickets")
            .into_iter()
            .map(|t| t.kind)
            .collect();
        assert_eq!(kinds, ["claim", "done", "review"]);
    }

    // 27 (18992 r2 L1) only the refusals `keep` keeps are answered again under their key
    #[test]
    fn a_kept_refusal_is_answered_again_and_another_leaves_the_key_free() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let first = file(&db, "t1", TicketKind::Claim, seat("seat_b"));
        assert_eq!(first, Wrote::Refused(FlowRefused::NotAssigned));
        role(&db, "r1", Role::Write, "seat_b", true);
        let later = file(&db, "t1", TicketKind::Claim, seat("seat_b"));
        assert!(matches!(later, Wrote::New(_)), "reason: refusal_kept");
        file(&db, "t2", TicketKind::Done, Filer::Person);
        let own = file(&db, "t3", TicketKind::Review, Filer::Person);
        assert_eq!(own, Wrote::Refused(FlowRefused::ReviewerIsAuthor));
        let again = file(&db, "t3", TicketKind::Review, Filer::Person);
        assert_eq!(again, Wrote::Replayed("author".into()), "reason: not_kept");
        let kept = db
            .keep_answer(key("k9", "h9"), "said".into())
            .expect("keep");
        assert_eq!(kept, Wrote::New(()));
        let same = db
            .keep_answer(key("k9", "h9"), "other".into())
            .expect("same");
        assert_eq!(same, Wrote::Replayed("said".into()));
        let other = db.keep_answer(key("k9", "h8"), "x".into()).expect("other");
        assert_eq!(other, Wrote::Conflict);
        assert_eq!(
            db.request("page:1", "k9").expect("read"),
            Some(("h9".to_owned(), "said".to_owned()))
        );
    }

    // 28 (afb95 M1) a verdict is written only while the done ticket it names is the latest
    #[test]
    fn a_verdict_holds_only_for_the_done_ticket_it_names() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let verdict = |id: &str, done: &str| {
            let t = NewTicket {
                id: id.into(),
                item: "i1".into(),
                kind: TicketKind::Verdict,
                body: "{}".into(),
                at: "t".into(),
            };
            db.verdict(t, done.into(), key(id, id), keep, |r| r.id.clone())
                .expect("verdict")
        };
        assert_eq!(
            verdict("v0", "t1"),
            Wrote::Refused(FlowRefused::NoDoneTicket)
        );
        file(&db, "t1", TicketKind::Done, Filer::Person);
        file(&db, "t2", TicketKind::Done, Filer::Person);
        assert_eq!(
            verdict("v1", "t1"),
            Wrote::Refused(FlowRefused::DoneChanged),
            "reason: an_older_done_accepted"
        );
        match verdict("v2", "t2") {
            Wrote::New(row) => {
                assert_eq!((row.kind.as_str(), row.who.as_str()), ("verdict", PERSON));
            }
            other => panic!("not written: {other:?}"),
        }
    }

    // 29 (1.2 §2) items under their parent, last of their siblings, at most ITEM_LEVEL_MAX deep;
    // an edit at its rev, a stale one kept as stale
    #[test]
    fn items_are_added_under_their_parent_and_edited_at_their_rev() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        let missing = add(&db, new_item("i0", None));
        assert_eq!(missing, Wrote::Refused(FlowRefused::ProjectMissing));
        with_item(&db);
        let two = added(add(&db, new_item("i2", Some("i1"))));
        assert_eq!((two.level, two.ord, two.rev), (2, 1, 1));
        let three = added(add(&db, new_item("i3", Some("i1"))));
        assert_eq!((three.level, three.ord), (2, 2));
        added(add(&db, new_item("i4", Some("i2"))));
        let deep = add(&db, new_item("i5", Some("i4")));
        assert_eq!(deep, Wrote::Refused(FlowRefused::TooDeep));
        let lost = add(&db, new_item("i6", Some("none")));
        assert_eq!(lost, Wrote::Refused(FlowRefused::ItemMissing));
        let p = db.project("p1").expect("read").expect("project");
        assert_eq!(p.tree_rev, 5, "reason: tree_rev_not_moved");
        let edit = |k: &str, rev: i64| {
            let e = ItemEdit {
                id: "i1".into(),
                rev,
                name: Some("renamed".into()),
                how_to_test: None,
                est_min: Some(15),
                tests: None,
            };
            db.edit_item(e, key(k, k), keep, |r| r.id.clone())
                .expect("edit")
        };
        let row = added(edit("e1", 1));
        assert_eq!((row.rev, row.name.as_str()), (2, "renamed"));
        assert_eq!(
            (row.how_to_test.as_str(), row.est_min),
            ("1. it runs", Some(15))
        );
        assert_eq!(edit("e2", 1), Wrote::Refused(FlowRefused::Stale(2)));
        assert_eq!(edit("e2", 1), Wrote::Replayed("stale 2".into()));
    }

    // ---- 甲段其餘 §A (5.1.4): lines of 怎麼試, moves, 先不做 ----

    fn numbered(row: &ItemRow) -> Vec<(i64, &str)> {
        row.tests.iter().map(|l| (l.n, l.text.as_str())).collect()
    }

    fn line(n: Option<i64>, text: &str) -> TestEdit {
        TestEdit {
            n,
            text: text.into(),
        }
    }

    const OPEN: &str = "open it";
    const CLICK: &str = "click go";
    const SEE: &str = "see the list";
    const SEE_ALL: &str = "see the whole list";
    const CLOSE: &str = "close it";

    // 30 (甲段其餘 §A) a version 2 file opens as version 3: each item's 怎麼試 cut into its lines,
    // numbered from 1, blank lines left out
    #[test]
    fn a_version_2_file_gets_each_items_lines_numbered_from_its_text() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        drop(db);
        let c = raw(&p);
        c.execute_batch(
            "DROP TRIGGER item_tests_no_update; DROP TRIGGER item_tests_no_delete;
             DROP TRIGGER item_tests_no_reuse; DROP TABLE item_tests;
             UPDATE items SET how_to_test = 'open it\n  click go \n\nsee the list' WHERE id = 'i1';
             PRAGMA user_version = 2;",
        )
        .expect("back to version 2");
        c.execute_batch(DROP_V4).expect("no version 4 tables");
        c.execute_batch(DROP_V6).expect("no version 6 table");
        c.execute_batch(DROP_V12).expect("no version 12 tables");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "item_tests"), LINE_COLS);
        let reuse = trigger_sql(&c, "item_tests_no_reuse");
        assert!(reuse.contains("append_only"), "reason: no_reuse_trigger");
        let row = db.item("i1").expect("read").expect("item");
        assert_eq!(
            numbered(&row),
            [(1, OPEN), (2, CLICK), (3, SEE)],
            "reason: lines_not_from_text"
        );
    }

    // 31 (甲段其餘 §A, 3.1 r2 N2) a line keeps its number when its text changes; one taken off
    // leaves its number empty and nothing is numbered again; a new line takes a number the item
    // never had; a number not in force is LineMissing and nothing changes; still so reopened
    #[test]
    fn test_lines_keep_their_numbers_and_one_taken_off_leaves_a_gap() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("kp", "hp"))
            .expect("project");
        let it = NewItem {
            how_to_test: format!("{OPEN}\n{CLICK}\n{SEE}"),
            ..new_item("i1", None)
        };
        let row = added(add(&db, it));
        assert_eq!(numbered(&row), [(1, OPEN), (2, CLICK), (3, SEE)]);
        let edit = |k: &str, rev: i64, tests: Option<Vec<TestEdit>>, text: Option<&str>| {
            let e = ItemEdit {
                id: "i1".into(),
                rev,
                name: None,
                how_to_test: text.map(Into::into),
                est_min: None,
                tests,
            };
            db.edit_item(e, key(k, k), keep, |r| r.id.clone())
                .expect("edit")
        };
        // the middle line taken off, the last one's text changed
        let two = vec![line(Some(1), OPEN), line(Some(3), SEE_ALL)];
        let row = added(edit("e1", 1, Some(two.clone()), None));
        assert_eq!(
            numbered(&row),
            [(1, OPEN), (3, SEE_ALL)],
            "reason: numbers_moved"
        );
        assert_eq!(row.how_to_test, format!("{OPEN}\n{SEE_ALL}"));
        // a new line takes 4, never the empty 2
        let mut three = two;
        three.push(line(None, CLOSE));
        let row = added(edit("e2", 2, Some(three), None));
        assert_eq!(
            numbered(&row),
            [(1, OPEN), (3, SEE_ALL), (4, CLOSE)],
            "reason: number_given_again"
        );
        let gone = edit("e3", 3, Some(vec![line(Some(2), CLICK)]), None);
        assert_eq!(gone, Wrote::Refused(FlowRefused::LineMissing(2)));
        // how_to_test alone: a line with the same text keeps its number
        let text = format!("{CLOSE}\n{OPEN}\nnew one");
        let row = added(edit("e4", 3, None, Some(&text)));
        assert_eq!(numbered(&row), [(1, OPEN), (4, CLOSE), (5, "new one")]);
        drop(db);
        let db = open_at(&p);
        let row = db.item("i1").expect("read").expect("item");
        assert_eq!(row.rev, 4);
        assert_eq!(numbered(&row), [(1, OPEN), (4, CLOSE), (5, "new one")]);
    }

    // 32 (甲段其餘 §A) a line's row is never changed, deleted or replaced
    #[test]
    fn item_tests_are_only_added() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let _db = open_at(&p);
        let c = raw(&p);
        c.execute(
            "INSERT INTO item_tests (item, n, rev, text, active, at)
             VALUES ('i1', 1, 1, 'open it', 1, 'now')",
            [],
        )
        .expect("line");
        assert!(refused(c.execute("UPDATE item_tests SET n = 2", [])));
        assert!(refused(c.execute("UPDATE item_tests SET text = 'x'", [])));
        assert!(refused(c.execute("DELETE FROM item_tests", [])));
        assert!(refused(c.execute(
            "INSERT OR REPLACE INTO item_tests (item, n, rev, text, active, at)
             VALUES ('i1', 1, 1, 'other', 1, 'now')",
            []
        )));
    }

    // 33 (甲段其餘 §A) a move at the tree_rev read: what is under the item moves with it; never
    // under itself or what is under it; never deeper than ITEM_LEVEL_MAX; a tree_rev read before
    // another change is TreeStale and nothing moves; the siblings are placed again
    #[test]
    fn a_move_checks_the_tree_rev_loops_and_depth_in_its_transaction() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        added(add(&db, new_item("i2", None)));
        added(add(&db, new_item("i3", Some("i1"))));
        let mv = |k: &str, id: &str, parent: Option<&str>, position: i64, tree_rev: i64| {
            let m = ItemMove {
                id: id.into(),
                parent: parent.map(Into::into),
                position,
                tree_rev,
            };
            db.move_item(m, key(k, k), keep, |r| r.id.clone())
                .expect("move")
        };
        let tree_rev = || db.project("p1").expect("read").expect("project").tree_rev;
        assert_eq!(tree_rev(), 4);
        let row = added(mv("m1", "i1", Some("i2"), 1, 4));
        assert_eq!(row.parent.as_deref(), Some("i2"));
        assert_eq!((row.level, row.ord), (2, 1));
        let i3 = db.item("i3").expect("read").expect("i3");
        assert_eq!(i3.level, 3, "reason: what_is_under_did_not_move");
        let cycle = Wrote::Refused(FlowRefused::Cycle);
        assert_eq!(
            mv("m2", "i2", Some("i3"), 1, 5),
            cycle,
            "reason: under_its_own"
        );
        assert_eq!(
            mv("m3", "i2", Some("i2"), 1, 5),
            cycle,
            "reason: under_itself"
        );
        added(add(&db, new_item("i4", None)));
        let deep = mv("m4", "i2", Some("i4"), 1, 6);
        assert_eq!(
            deep,
            Wrote::Refused(FlowRefused::TooDeep),
            "reason: too_deep"
        );
        let stale = mv("m5", "i4", Some("i2"), 1, 5);
        assert_eq!(stale, Wrote::Refused(FlowRefused::TreeStale(6)));
        let i4 = db.item("i4").expect("read").expect("i4");
        assert!(i4.parent.is_none(), "reason: stale_move_moved");
        let row = added(mv("m6", "i4", None, 1, 6));
        assert_eq!(row.ord, 1);
        let i2 = db.item("i2").expect("read").expect("i2");
        assert_eq!(i2.ord, 2, "reason: siblings_not_placed_again");
        assert_eq!(tree_rev(), 7);
    }

    // 34 (甲段其餘 §A) 先不做 writes the time and the reason and keeps the item; at a stale rev,
    // or put aside already, nothing changes; still so reopened
    #[test]
    fn a_skip_keeps_the_item_with_its_time_and_reason() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        let skip = |k: &str, rev: i64| {
            let s = ItemSkip {
                id: "i1".into(),
                rev,
                why: "later".into(),
            };
            db.skip_item(s, key(k, k), keep, |r| r.id.clone())
                .expect("skip")
        };
        assert_eq!(skip("s0", 9), Wrote::Refused(FlowRefused::Stale(1)));
        let row = added(skip("s1", 1));
        assert_eq!(row.skip_at.as_deref(), Some("2026-12-11T09:00:00.000Z"));
        assert_eq!((row.skip_why.as_deref(), row.rev), (Some("later"), 2));
        assert_eq!(skip("s2", 2), Wrote::Refused(FlowRefused::AlreadySkipped));
        drop(db);
        let db = open_at(&p);
        let row = db
            .item("i1")
            .expect("read")
            .expect("reason: skipped_item_gone");
        assert_eq!(row.skip_why.as_deref(), Some("later"));
    }

    // 35 (甲段其餘 §A) a project's tree: by level, parent and place, each item with its lines
    #[test]
    fn the_tree_reads_every_item_with_its_lines() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        added(add(&db, new_item("i2", Some("i1"))));
        added(add(&db, new_item("i0", None)));
        let t = db.tree("p1").expect("read").expect("tree");
        assert_eq!(t.project.tree_rev, 4);
        let ids: Vec<&str> = t.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["i1", "i0", "i2"]);
        assert_eq!(numbered(&t.items[0]), [(1, "1. it runs")]);
        assert!(db.tree("none").expect("read").is_none());
    }

    // ---- 甲段其餘 §C (3.4.0): needs and resource marks (version 4) ----

    /// What a file below version 4 does not have (the older-file tests take it away first),
    /// version 5's table with it (as `DROP_V5`).
    const DROP_V4: &str = "
        DROP TRIGGER item_sendbacks_no_update; DROP TRIGGER item_sendbacks_no_delete;
        DROP TRIGGER item_sendbacks_no_reuse; DROP TABLE item_sendbacks;
        DROP TRIGGER item_needs_no_update; DROP TRIGGER item_needs_no_delete;
        DROP TRIGGER item_needs_no_reuse; DROP TABLE item_needs;
        DROP TRIGGER resource_marks_no_update; DROP TRIGGER resource_marks_no_delete;
        DROP TRIGGER resource_marks_no_reuse; DROP TABLE resource_marks;";

    const DROP_V6: &str = "
        DROP TRIGGER ticket_checks_no_update; DROP TRIGGER ticket_checks_no_delete;
        DROP TRIGGER ticket_checks_no_reuse; DROP TABLE ticket_checks;";

    fn mark(id: &str, state: &str, since_ms: i64) -> ResourceMark {
        ResourceMark {
            id: id.into(),
            item: "i1".into(),
            state: state.into(),
            from_cell: "build".into(),
            to_cell: "review".into(),
            who: "seat:a".into(),
            need: 10_000_000_000,
            free: Some(5_000_000_000),
            since_ms,
            at: "2026-12-11T09:00:00.000Z".into(),
        }
    }

    // 36 (甲段其餘 §C) a claim's need is written with the claim, the last one counts; a need
    // on a done ticket is not written; a version 3 file gets the two tables when it opens
    #[test]
    fn a_claims_need_is_kept_with_the_claim_and_a_version_3_file_gets_the_tables() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        assert_eq!(db.need_of("i1").expect("need"), None);
        let claim = |id: &str, kind: TicketKind, need: i64| {
            let t = NewTicket {
                id: id.into(),
                item: "i1".into(),
                kind,
                body: "claim".into(),
                at: "t".into(),
            };
            let w = db
                .file_ticket_need(t, Filer::Person, Some(need), key(id, id), keep, |r| {
                    r.id.clone()
                })
                .expect("file");
            assert!(matches!(w, Wrote::New(_)), "{w:?}");
        };
        claim("c1", TicketKind::Claim, 10_000_000_000);
        claim("c2", TicketKind::Claim, 20_000_000_000);
        claim("d1", TicketKind::Done, 90_000_000_000);
        assert_eq!(db.need_of("i1").expect("need"), Some(20_000_000_000));
        drop(db);
        let c = raw(&p);
        assert!(refused(c.execute("UPDATE item_needs SET bytes = 1", [])));
        assert!(refused(c.execute("DELETE FROM item_needs", [])));
        c.execute_batch(DROP_V4).expect("drop");
        c.execute_batch(DROP_V6).expect("drop 6");
        c.execute_batch(DROP_V12).expect("no version 12 tables");
        c.pragma_update(None, "user_version", 3).expect("back to 3");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "item_needs"), NEED_COLS);
        assert_eq!(table_cols(&c, "resource_marks"), MARK_COLS);
        assert_eq!(db.need_of("i1").expect("need"), None);
        assert!(db.waiting_marks().expect("marks").is_empty());
    }

    // 37 (甲段其餘 §C) a task's state is its last mark; a mark written after another write
    // came first is refused; the waiting list is the tasks whose last mark waits, oldest first
    #[test]
    fn the_last_mark_is_the_state_and_a_stale_one_is_refused() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        assert!(db.add_mark(mark("m1", MARK_WAITING, 5), None).expect("m1"));
        assert!(
            !db.add_mark(mark("m2", MARK_WAITING, 5), None).expect("m2"),
            "reason: stale_mark_written"
        );
        let mut other = mark("n1", MARK_WAITING, 3);
        other.item = "i2".into();
        assert!(db.add_mark(other, None).expect("n1"));
        let waiting: Vec<String> = db
            .waiting_marks()
            .expect("waiting")
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(waiting, ["n1", "m1"], "reason: not_oldest_first");
        let resumed = mark("m3", MARK_RESUMED, 5);
        assert!(db.add_mark(resumed, Some("m1".into())).expect("m3"));
        assert!(!db
            .add_mark(mark("m4", MARK_ASKED, 5), Some("m1".into()))
            .expect("m4"));
        let last = db.last_mark("i1").expect("last").expect("a mark");
        assert_eq!(
            (last.id.as_str(), last.state.as_str()),
            ("m3", MARK_RESUMED)
        );
        assert_eq!(last.free, Some(5_000_000_000));
        let left = db.waiting_marks().expect("waiting");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].item, "i2");
        drop(db);
        let c = raw(&p);
        assert!(refused(
            c.execute("UPDATE resource_marks SET state = 'waiting'", [])
        ));
        assert!(refused(c.execute("DELETE FROM resource_marks", [])));
    }

    // ---- 甲段其餘 §E (6.1): the person's 「不對」 (version 5) ----

    /// What a file below version 5 does not have.
    const DROP_V5: &str = "
        DROP TRIGGER item_sendbacks_no_update; DROP TRIGGER item_sendbacks_no_delete;
        DROP TRIGGER item_sendbacks_no_reuse; DROP TABLE item_sendbacks;";

    fn done_on_i1(db: &FlowDb, id: &str) {
        let t = NewTicket {
            id: id.into(),
            item: "i1".into(),
            kind: TicketKind::Done,
            body: "done".into(),
            at: "t".into(),
        };
        let w = db
            .file_ticket(t, Filer::Person, key(id, id), keep, |r| r.id.clone())
            .expect("done");
        assert!(matches!(w, Wrote::New(_)), "{w:?}");
    }

    fn not_ok(db: &FlowDb, id: &str, done: &str, lines: Vec<i64>) -> Wrote<SentBack> {
        let t = NewTicket {
            id: id.into(),
            item: "i1".into(),
            kind: TicketKind::Verdict,
            body: "not_ok".into(),
            at: "t".into(),
        };
        let back = NewSendBack {
            lines,
            saw: "the list stays empty".into(),
            writer: Some("seat_w2".into()),
            writer_name: Some("W2".into()),
            told: false,
        };
        let k = key(id, id);
        let w = db.send_back(t, done.into(), back, k, keep, |s| s.back.id.clone());
        w.expect("send back")
    }

    // 38 (甲段其餘 §E) a 「不對」 is written with its verdict, lines in force only; the writer is
    // the latest named; the row is only added; a version 4 file gets the table when it opens
    #[test]
    fn a_send_back_is_kept_with_its_verdict_and_a_version_4_file_gets_the_table() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        assert_eq!(db.writer("i1").expect("writer"), None);
        let named = |id: &str, seat: &str, active: bool| {
            matches!(role(&db, id, Role::Write, seat, active), Wrote::New(_))
        };
        assert!(named("r1", "seat_w1", true));
        assert!(named("r2", "seat_w2", true));
        assert_eq!(db.writer("i1").expect("writer").as_deref(), Some("seat_w2"));
        assert!(named("r3", "seat_w2", false));
        assert_eq!(
            db.writer("i1").expect("writer").as_deref(),
            Some("seat_w1"),
            "reason: writer_not_the_latest_in_force"
        );
        done_on_i1(&db, "t1");
        // line 2 was never given: nothing written
        let missing = not_ok(&db, "v0", "t1", vec![1, 2]);
        assert_eq!(missing, Wrote::Refused(FlowRefused::LineMissing(2)));
        assert!(db.sendback("v0").expect("read").is_none());
        let lone = db.ticket("v0").expect("read");
        assert!(lone.is_none(), "reason: verdict_without_its_row");
        let sent = match not_ok(&db, "v1", "t1", vec![1]) {
            Wrote::New(s) => s,
            other => panic!("not sent back: {other:?}"),
        };
        assert_eq!(sent.ticket.kind, "verdict");
        assert_eq!(sent.back.lines, [1]);
        let read = db.sendback("v1").expect("read").expect("row");
        assert_eq!(read, sent.back, "reason: row_not_as_written");
        assert_eq!(db.last_sendback("i1").expect("last"), Some(sent.back));
        // a done filed since: the 「不對」 on the older one is refused
        done_on_i1(&db, "t2");
        let changed = not_ok(&db, "v2", "t1", vec![1]);
        assert_eq!(changed, Wrote::Refused(FlowRefused::DoneChanged));
        let un: Vec<Unjournaled> = db
            .unjournaled()
            .expect("unjournaled")
            .into_iter()
            .filter(|u| u.table == FlowTable::SendBacks)
            .collect();
        assert_eq!(un.len(), 1);
        assert_eq!(un[0].event_id(), "dev-flow:item_sendbacks:v1");
        let marked = db.mark_journaled(FlowTable::SendBacks, "v1".into());
        assert!(marked.expect("mark"));
        drop(db);
        let c = raw(&p);
        assert!(refused(c.execute("UPDATE item_sendbacks SET told = 1", [])));
        assert!(refused(c.execute("DELETE FROM item_sendbacks", [])));
        c.execute_batch(DROP_V5).expect("drop");
        c.execute_batch(DROP_V6).expect("drop 6");
        c.execute_batch(DROP_V12).expect("no version 12 tables");
        c.pragma_update(None, "user_version", 4).expect("back to 4");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "item_sendbacks"), SENDBACK_COLS);
        assert_eq!(db.last_sendback("i1").expect("last"), None);
    }

    fn step_row(id: &str, from: &str, to: &str, ticket: Option<&str>) -> StepRow {
        StepRow {
            id: id.into(),
            item: "i1".into(),
            from_cell: from.into(),
            to_cell: to.into(),
            ruleset: "builtin:general".into(),
            ruleset_version: 1,
            ticket: ticket.map(Into::into),
            prompt: "go".into(),
            at: "2026-12-11T09:00:00.000Z".into(),
        }
    }

    fn work_span(id: &str) -> NewSpan {
        NewSpan {
            id: id.into(),
            run: "task:i1".into(),
            cell: "code".into(),
            who: "s1".into(),
            kind: "work".into(),
            start_at: "2026-12-11T09:00:00.000Z".into(),
            ended: None,
        }
    }

    fn checked(head: &str) -> NewCheck {
        NewCheck {
            head: Some(head.into()),
            about: None,
            verdict: None,
            checks: "{}".into(),
        }
    }

    // 39 (3.1 §2, 1.1) a ticket, AIB's checks of it, its step move and the spans it begins are
    // one transaction: a step planned on a last step that moved writes none of the four; a
    // version 5 file gets ticket_checks when it opens
    #[test]
    fn a_ticket_its_checks_and_its_step_are_written_together_or_not_at_all() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        let head = "a".repeat(40);
        let t = |id: &str| NewTicket {
            id: id.into(),
            item: "i1".into(),
            kind: TicketKind::Claim,
            body: "{}".into(),
            at: "t".into(),
        };
        let extra = TicketExtra {
            need: None,
            check: Some(checked(&head)),
            step: Some(StepWrite {
                after: None,
                step: step_row("s1", "claim", "code", Some("c1")),
                close: Vec::new(),
                open: vec![work_span("sp1")],
            }),
        };
        let w = db
            .file_ticket_with(t("c1"), Filer::Person, extra, key("c1", "c1"), keep, |r| {
                r.id.clone()
            })
            .expect("file");
        assert!(matches!(w, Wrote::New(_)), "{w:?}");
        let ch = db.check("c1").expect("check").expect("a check");
        assert_eq!(
            ch.head.as_deref(),
            Some(head.as_str()),
            "reason: head_not_full"
        );
        assert_eq!(db.last_step("i1").expect("step").expect("a step").id, "s1");
        assert_eq!(db.open_spans().expect("spans").len(), 1);
        // the same plan again: its last step is s1 now, so nothing of the second is written
        let stale = TicketExtra {
            need: None,
            check: Some(checked(&head)),
            step: Some(StepWrite {
                after: None,
                step: step_row("s2", "claim", "code", Some("c2")),
                close: Vec::new(),
                open: vec![work_span("sp2")],
            }),
        };
        let w = db
            .file_ticket_with(t("c2"), Filer::Person, stale, key("c2", "c2"), keep, |r| {
                r.id.clone()
            })
            .expect("file");
        assert_eq!(w, Wrote::Refused(FlowRefused::StepMoved));
        assert!(
            db.ticket("c2").expect("read").is_none(),
            "reason: ticket_kept"
        );
        assert!(
            db.check("c2").expect("read").is_none(),
            "reason: check_kept"
        );
        assert_eq!(
            db.steps_of("i1").expect("steps").len(),
            1,
            "reason: step_kept"
        );
        assert_eq!(
            db.open_spans().expect("spans").len(),
            1,
            "reason: span_kept"
        );
        assert!(db.request("page:1", "c2").expect("req").is_none());
        // a move with no ticket: after s1 it is written, after anything else it is not
        let on = StepWrite {
            after: Some("s1".into()),
            step: step_row("s3", "code", "review_other", None),
            close: Vec::new(),
            open: Vec::new(),
        };
        assert!(db.move_step(on.clone()).expect("move"));
        assert!(
            !db.move_step(on).expect("move again"),
            "reason: stale_move_written"
        );
        assert_eq!(db.checks_of("i1").expect("checks").len(), 1);
        drop(db);
        let c = raw(&p);
        assert!(refused(
            c.execute("UPDATE ticket_checks SET head = NULL", [])
        ));
        assert!(refused(c.execute("DELETE FROM ticket_checks", [])));
        c.execute_batch(DROP_V6).expect("drop");
        c.execute_batch(DROP_V12).expect("no version 12 tables");
        // the version before ticket_checks: 5, 甲段其餘 §E's item_sendbacks stays
        c.pragma_update(None, "user_version", 5).expect("back to 5");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "ticket_checks"), CHECK_COLS);
        assert!(db.check("c1").expect("read").is_none());
        assert_eq!(
            db.steps_of("i1").expect("steps").len(),
            2,
            "reason: rows_lost"
        );
    }

    // ---- version 12 (3.3.5 做法 r3 §6, §8) ----

    const DROP_V12: &str = "
        DROP TRIGGER proposals_no_update; DROP TRIGGER proposals_no_delete;
        DROP TRIGGER proposals_no_reuse; DROP TABLE proposals;
        DROP TRIGGER estimates_no_update; DROP TRIGGER estimates_no_delete;
        DROP TRIGGER estimates_no_reuse; DROP TABLE estimates;";

    fn proposal(id: &str, parent: &str) -> NewProposal {
        NewProposal {
            id: id.into(),
            parent: parent.into(),
            name: format!("task {id}"),
            how_to_test: "open it\nsee the pear".into(),
            who: "page:1".into(),
        }
    }

    fn proposed(db: &FlowDb, p: NewProposal, k: &str) -> Wrote<ProposalRow> {
        db.propose(p, key(k, k), keep, |r| r.id.clone())
            .expect("propose")
    }

    fn estimated(db: &FlowDb, id: &str, rev: i64, who: &str) -> Wrote<EstimateRow> {
        let e = NewEstimate {
            id: format!("e-{id}-{rev}-{who}"),
            proposal: "q1".into(),
            proposal_rev: rev,
            minutes: 45,
            why: "one file".into(),
            who: who.into(),
        };
        let k = e.id.clone();
        db.estimate(e, key(&k, &k), keep, |r| r.id.clone())
            .expect("estimate")
    }

    fn accepted(db: &FlowDb, rev: i64, estimate: &str, k: &str) -> Wrote<ItemRow> {
        let a = ProposalAccept {
            proposal: "q1".into(),
            rev,
            estimate: estimate.into(),
        };
        db.accept_proposal(a, key(k, k), keep, |r| r.id.clone())
            .expect("accept")
    }

    fn items_now(db: &FlowDb) -> Vec<String> {
        let t = db.tree("p1").expect("tree").expect("project");
        t.items.into_iter().map(|i| i.id).collect()
    }

    // 40 (3.3.5 18992 M3, 做法 r3 §8) a version 6 file with rows opens at version 12: every
    // old row as it was, the two new tables with their triggers, in one transaction
    #[test]
    fn a_version_6_file_gets_proposals_and_estimates_and_keeps_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        added(add(&db, new_item("i2", Some("i1"))));
        let before = db.tree("p1").expect("tree");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_V12).expect("no version 12 tables");
        c.pragma_update(None, "user_version", 6).expect("back to 6");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(V_PROPOSALS, FLOW_SCHEMA);
        assert_eq!(table_cols(&c, "proposals"), PROPOSAL_COLS);
        assert_eq!(table_cols(&c, "estimates"), ESTIMATE_COLS);
        for t in ["proposals", "estimates"] {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(reuse.contains("append_only"), "reason: no_reuse {t}");
        }
        assert_eq!(db.tree("p1").expect("tree"), before, "reason: rows_changed");
        // only added: a proposal row is never changed or taken away
        role(&db, "r1", Role::Write, "s1", true);
        let w = proposed(&db, proposal("q1", "i1"), "k1");
        assert!(matches!(w, Wrote::New(_)), "{w:?}");
        assert!(refused(c.execute("UPDATE proposals SET name = 'x'", [])));
        assert!(refused(c.execute("DELETE FROM proposals", [])));
    }

    // 41 (做法 r3 §8) an upgrade that fails half way leaves the version it had and no table of
    // the new one; the file opens once what stopped it is gone
    #[test]
    fn an_upgrade_that_fails_half_way_leaves_the_old_version_and_no_new_table() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_V12).expect("no version 12 tables");
        // proposals is made first; a table already named estimates stops the second CREATE
        c.execute_batch("CREATE TABLE estimates (x INTEGER); PRAGMA user_version = 6;")
            .expect("in the way");
        drop(c);
        assert!(matches!(refused_with(&p), FlowOpenError::Sqlite(_)));
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, 6, "reason: version_moved_on_a_failed_upgrade");
        let made: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name LIKE 'proposals%'",
                [],
                |r| r.get(0),
            )
            .expect("master");
        assert_eq!(made, 0, "reason: half_an_upgrade_left");
        c.execute_batch("DROP TABLE estimates;").expect("out of the way");
        drop(c);
        let db = open_at(&p);
        assert_eq!(items_now(&db), ["i1"], "reason: rows_lost");
    }

    // 42 (3.3.5) a proposal is no item until it is accepted, with an estimate of the words it
    // has now by a seat that writes its small item; accepted once, under its small item
    #[test]
    fn a_proposal_becomes_a_task_only_when_accepted_with_an_estimate_of_its_words() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        role(&db, "r1", Role::Write, "s1", true);
        let w = proposed(&db, proposal("q1", "i1"), "k1");
        let Wrote::New(q) = w else {
            panic!("not proposed: {w:?}");
        };
        assert_eq!((q.rev, q.project.as_str()), (1, "p1"));
        assert_eq!(items_now(&db), ["i1"], "reason: a_proposal_is_an_item");
        // no estimate yet
        let none = accepted(&db, 1, "e-q1-1-s1", "a1");
        assert_eq!(none, Wrote::Refused(FlowRefused::NotEstimated));
        // a seat not named to write the small item
        let other = estimated(&db, "q1", 1, "s2");
        assert_eq!(other, Wrote::Refused(FlowRefused::NotAssigned));
        assert!(matches!(estimated(&db, "q1", 1, "s1"), Wrote::New(_)));
        assert!(db.proposal("q1").expect("read").expect("q1").estimated());
        // the words changed: the estimate of rev 1 no longer counts
        let e = ProposalEdit {
            id: "q1".into(),
            rev: 1,
            name: "task q1, two pears".into(),
            how_to_test: "open it".into(),
            who: "page:1".into(),
        };
        let w = db
            .edit_proposal(e, key("k2", "k2"), keep, |r| r.id.clone())
            .expect("edit");
        assert!(
            matches!(&w, Wrote::New(r) if r.rev == 2 && !r.estimated()),
            "{w:?}"
        );
        let old = accepted(&db, 2, "e-q1-1-s1", "a2");
        assert_eq!(old, Wrote::Refused(FlowRefused::NotEstimated));
        let stale = estimated(&db, "q1", 1, "s1");
        assert_eq!(stale, Wrote::Refused(FlowRefused::Stale(2)));
        assert!(matches!(estimated(&db, "q1", 2, "s1"), Wrote::New(_)));
        assert_eq!(items_now(&db), ["i1"], "reason: an_estimate_is_an_item");
        // accepted at rev 2 with that estimate: the task under i1, the estimate's minutes
        let w = accepted(&db, 2, "e-q1-2-s1", "a3");
        let Wrote::New(task) = w else {
            panic!("not accepted: {w:?}");
        };
        assert_eq!(task.id, item_of_proposal("q1"));
        assert_eq!(
            (task.parent.as_deref(), task.level, task.est_min),
            (Some("i1"), 2, Some(45))
        );
        assert_eq!(task.tests.len(), 1, "reason: lines_not_written");
        assert_eq!(items_now(&db), ["i1", task.id.as_str()]);
        let again = accepted(&db, 2, "e-q1-2-s1", "a4");
        assert_eq!(again, Wrote::Refused(FlowRefused::AlreadyAccepted));
        let q = db.proposal("q1").expect("read").expect("q1");
        assert_eq!(q.accepted.as_deref(), Some(task.id.as_str()));
    }

    // 44 (3.3.5 afb95 L1, N2) 同意 is for the estimate the window showed: another estimate of
    // the same rev since is not it; an estimate whose seat no longer writes the small item is
    // none; nothing is written for either
    #[test]
    fn an_accept_takes_only_the_latest_estimate_of_a_seat_still_writing() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        role(&db, "r1", Role::Write, "s1", true);
        role(&db, "r2", Role::Write, "s3", true);
        assert!(matches!(proposed(&db, proposal("q1", "i1"), "k1"), Wrote::New(_)));
        assert!(matches!(estimated(&db, "q1", 1, "s1"), Wrote::New(_)));
        assert!(matches!(estimated(&db, "q1", 1, "s3"), Wrote::New(_)));
        let shown_before = accepted(&db, 1, "e-q1-1-s1", "a1");
        assert_eq!(shown_before, Wrote::Refused(FlowRefused::NotEstimated));
        role(&db, "r3", Role::Write, "s3", false);
        let taken_off = accepted(&db, 1, "e-q1-1-s3", "a2");
        assert_eq!(taken_off, Wrote::Refused(FlowRefused::NotEstimated));
        assert_eq!(items_now(&db), ["i1"], "reason: written_for_another_estimate");
    }

    // 43 (3.3.5) a task is proposed under a small item only, not one put aside or accepted
    #[test]
    fn a_task_is_proposed_under_an_open_small_item_only() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        added(add(&db, new_item("i2", Some("i1"))));
        let under_task = proposed(&db, proposal("q2", "i2"), "k1");
        assert_eq!(under_task, Wrote::Refused(FlowRefused::NotSmallItem));
        let nowhere = proposed(&db, proposal("q3", "i9"), "k2");
        assert_eq!(nowhere, Wrote::Refused(FlowRefused::ItemMissing));
        // the small item accepted (對 on its latest done ticket): back to the discussion
        assert!(!db.done("i1").expect("done"));
        done_on_i1(&db, "d1");
        let t = NewTicket {
            id: "v1".into(),
            item: "i1".into(),
            kind: TicketKind::Verdict,
            body: format!(r#"{{"verdict":"{VERDICT_PASS}","done_ticket":"d1"}}"#),
            at: "t".into(),
        };
        let w = db
            .verdict(t, "d1".into(), key("v1", "v1"), keep, |r| r.id.clone())
            .expect("verdict");
        assert!(matches!(w, Wrote::New(_)), "{w:?}");
        assert!(db.done("i1").expect("done"), "reason: ok_not_done");
        let late = proposed(&db, proposal("q4", "i1"), "k3");
        assert_eq!(late, Wrote::Refused(FlowRefused::ItemDone));
        // a done ticket after the 對 opens it again
        done_on_i1(&db, "d2");
        assert!(!db.done("i1").expect("done"), "reason: old_ok_counts");
        assert!(db.proposals_of("p1").expect("list").is_empty());
    }
}
