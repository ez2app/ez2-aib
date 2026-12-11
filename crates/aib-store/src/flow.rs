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
//! **Version 10, [`V_DRAFTS`]** (FLOW 4.1 做法 r3; 18992 r2, aeb5c r3): a project's talk and its
//! draft. `project_threads`: the project's one thread (a free thread of aibd's threads) and the
//! seat that collects its points (收整理); a new collector is a new row, the project's last row is
//! in force and its thread never changes. `points`: a point a row a rev (改 = the next rev, the
//! old rev stays). `drafts`: a version of the project's draft, made by aibd from the last rev of
//! each point; `draft_locks`: a draft confirmed, under the draft's own id, so a draft is locked
//! once (the INSERT trigger and the key both refuse a second row). `point_puts`: each write of a
//! point under `<point>:<rev>`, so its event tells the page (18992 4.1 r1 L1). All five only
//! added, with the same three triggers. Other branches hold versions 7 to 9: this step stands on
//! its own and a version 6 file comes straight here (`from < V_DRAFTS`); the merge numbers it
//! again.
//!
//! **Version 13, [`V_SPLIT`]** (FLOW 乙段 5.1.1-5.1.3 做法 r3; aeb5c r2, 18992 r1): the draft
//! broken into four layers (總綱 → 大項目 → 小項目 → 任務), the person's order and 先不做. The
//! layers are items at levels 1-4 ([`LEVEL_OUTLINE`] … [`LEVEL_TASK`]); `items` gets no column
//! (3.3 r3: an upgrade only creates tables). `breakdowns`: a version of a project's breakdown
//! (重拆 is the next version, the old one stays), its tree as sent and the draft rows it left
//! out with why. `item_marks`: what an item is marked with (`from_breakdown` and its version,
//! `split_key` the key the AI gave it, `too_big`, `how_to_test_locked`). `item_prereqs`: an
//! item's 要先有 (a row a change; the last row of an (item, needs) is in force). `defers`: each
//! 先不做 and 加回來, a row each, with the item's parent and place then. `project_breakers`: the
//! seat that breaks the project's draft (拆解席; none: the talk's collector). All five only
//! added, with the same three triggers. **The tree now** is one function, [`current_items_in`]
//! (18992 r1 L1): the latest version's items and those added by hand after it, or every item of
//! a project never broken down; the tree read, a claim and 5.2 read it. Versions 11 and 12 are
//! other branches': a file at [`V_DRAFTS`] comes straight here (`from < V_SPLIT`).
//!
//! **Version 14, [`V_SUMMARY`]** (FLOW 乙段 5.2.1, 5.2.2, 5.2.4 做法 r3b; 18992 r1/r2, aeb5c
//! r3/r3b): the AI's summary of a breakdown and the team it suggests. `summary_rounds`: one
//! round of reading (產生總結), with the tree_rev it started at, the brands asked, the words each
//! reading seat is given, AIB's own findings (順序反了, 少了前面) and when it times out; a project
//! has one round running at a time (a round with no `summaries` row). `summary_findings`: what
//! a brand did in a round, aibd's own record (R33): a `reading` row when its seat is named, then
//! one ending row (`replied` with the checked findings, `unreadable`, `timeout`, `not_opened`,
//! `failed`). `summaries`: the merged summary of a round, written once when every brand ended,
//! with the tree_rev at the end (aeb5c r3b N1). `summary_goes`: 「還是照這樣開始」. `team_plans`:
//! a version of the team (5.2.4), the breaker's or the page's. All five only added, with the
//! same three triggers. Versions above 13 are other branches' too: this step stands on its own
//! (`from < V_SUMMARY`) and the merge numbers it again.
//!
//! Same shape as [`crate::MessageDb`]: one writer thread, read connections per call.

use crate::{Result, StoreError};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row, Transaction};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

/// The version that made the talk and draft tables (FLOW 4.1); named on its own so a merge
/// with the other versions after 6 numbers it again in one place.
pub const V_DRAFTS: i64 = 10;
/// The version that made the breakdown tables (FLOW 5.1.1-5.1.3); 11 and 12 are other
/// branches', so a merge numbers it again here only.
pub const V_SPLIT: i64 = 13;
/// The version that made the summary and team tables (FLOW 5.2.1, 5.2.2, 5.2.4); named on its
/// own so a merge numbers it again here only.
pub const V_SUMMARY: i64 = 14;
/// `PRAGMA user_version` this build writes and reads.
pub const FLOW_SCHEMA: i64 = V_SUMMARY;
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

/// Version [`V_DRAFTS`] (FLOW 4.1 做法 r3 §1-§3). `project_threads.collector` is `seat:<id>`;
/// `set_by` the page that set it. A point's `state` is `decided`, `open` or `not_this_version`,
/// its `source` `human_post`, `human_page` or `ai_suggest`; `post_id` and `quote` are the
/// person's post and the words quoted from it (`human_post` only); `who` wrote the rev
/// (`person` the page, `seat:<id>` a seat). A draft's `rows_json` is the rows aibd made, its
/// `sha256` their hash; a lock's `id` is the draft's.
const TABLES_DRAFTS: &str = "
CREATE TABLE project_threads (
    id        TEXT PRIMARY KEY,
    project   TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    collector TEXT NOT NULL,
    set_by    TEXT NOT NULL,
    at        TEXT NOT NULL
);
CREATE INDEX project_threads_of ON project_threads (project);
CREATE TABLE points (
    id      TEXT NOT NULL,
    rev     INTEGER NOT NULL,
    project TEXT NOT NULL,
    text    TEXT NOT NULL,
    state   TEXT NOT NULL,
    source  TEXT NOT NULL,
    post_id TEXT,
    quote   TEXT,
    who     TEXT NOT NULL,
    at      TEXT NOT NULL,
    PRIMARY KEY (id, rev)
);
CREATE INDEX points_of ON points (project);
CREATE TABLE drafts (
    id        TEXT PRIMARY KEY,
    project   TEXT NOT NULL,
    version   INTEGER NOT NULL,
    rows_json TEXT NOT NULL,
    sha256    TEXT NOT NULL,
    made_at   TEXT NOT NULL,
    journaled INTEGER NOT NULL DEFAULT 0,
    UNIQUE (project, version)
);
CREATE TABLE draft_locks (
    id        TEXT PRIMARY KEY,
    project   TEXT NOT NULL,
    version   INTEGER NOT NULL,
    sha256    TEXT NOT NULL,
    who       TEXT NOT NULL,
    at        TEXT NOT NULL,
    journaled INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE point_puts (
    id        TEXT PRIMARY KEY,
    project   TEXT NOT NULL,
    point     TEXT NOT NULL,
    rev       INTEGER NOT NULL,
    at        TEXT NOT NULL,
    journaled INTEGER NOT NULL DEFAULT 0
);
";

/// Version [`V_SPLIT`] (FLOW 5.1.1-5.1.3 做法 r3 §1, §3; 18992 r1 L1-L3). A breakdown's
/// `tree_json` is the tree as aibd took it (each item's id, key, from_rows, part, …), its
/// `rows_skipped_json` the draft rows the AI left out and why; `who` is `seat:<id>`. A mark's
/// `value` is text (a version, a key, a hash). An item_prereqs row is `active` 1 (named) or 0
/// (taken off). A defer's `action` is `defer` or `undefer`, `reason` the person's (none) or a
/// code of the flow's own ([`WHY_ALL_TASKS`], [`WHY_WITH_TASK`]), `parent` and `position` the
/// place the item had; `who` is `person` or [`BY_FLOW`].
const TABLES_SPLIT: &str = "
CREATE TABLE breakdowns (
    id                TEXT PRIMARY KEY,
    project           TEXT NOT NULL,
    version           INTEGER NOT NULL,
    draft_version     INTEGER NOT NULL,
    tree_json         TEXT NOT NULL,
    rows_skipped_json TEXT NOT NULL,
    who               TEXT NOT NULL,
    at                TEXT NOT NULL,
    journaled         INTEGER NOT NULL DEFAULT 0,
    UNIQUE (project, version)
);
CREATE TABLE item_marks (
    id    TEXT PRIMARY KEY,
    item  TEXT NOT NULL,
    kind  TEXT NOT NULL,
    value TEXT NOT NULL,
    at    TEXT NOT NULL
);
CREATE INDEX item_marks_of ON item_marks (item, kind);
CREATE TABLE item_prereqs (
    id                TEXT PRIMARY KEY,
    item              TEXT NOT NULL,
    needs             TEXT NOT NULL,
    breakdown_version INTEGER NOT NULL,
    active            INTEGER NOT NULL,
    who               TEXT NOT NULL,
    at                TEXT NOT NULL
);
CREATE INDEX item_prereqs_of ON item_prereqs (item);
CREATE TABLE defers (
    id       TEXT PRIMARY KEY,
    project  TEXT NOT NULL,
    item     TEXT NOT NULL,
    action   TEXT NOT NULL,
    reason   TEXT,
    parent   TEXT,
    position INTEGER NOT NULL,
    who      TEXT NOT NULL,
    at       TEXT NOT NULL
);
CREATE INDEX defers_of ON defers (item);
CREATE TABLE project_breakers (
    id      TEXT PRIMARY KEY,
    project TEXT NOT NULL,
    breaker TEXT NOT NULL,
    set_by  TEXT NOT NULL,
    at      TEXT NOT NULL
);
CREATE INDEX project_breakers_of ON project_breakers (project);
";

/// Version [`V_SUMMARY`] (FLOW 5.2 做法 r3b §1, §2, §3). A round's `brands_json` is the brands
/// asked, in order; `input_text` the words every reading seat of it is given (the breakdown's
/// own words only, R32; aeb5c r3 L1); `aib_json` AIB's own findings at the start; `due_unix` when
/// the round times out (seconds). A finding row's `summary` is the round's id, `seat` and `model`
/// as aibd read them from the seat (none when no seat was opened or it never said its model),
/// `finding_json` what the brand gave, checked, or why it gave nothing usable. A summary's
/// `rows_json` is the merged rows, `headline` `change` or `ok`. A team plan's `plan_json` is the
/// checked team; `from_ai` 1 for the breaker's.
const TABLES_SUMMARY: &str = "
CREATE TABLE summary_rounds (
    id                TEXT PRIMARY KEY,
    project           TEXT NOT NULL,
    breakdown_version INTEGER NOT NULL,
    tree_rev          INTEGER NOT NULL,
    brands_json       TEXT NOT NULL,
    chars             INTEGER NOT NULL,
    input_text        TEXT NOT NULL,
    aib_json          TEXT NOT NULL,
    due_unix          INTEGER NOT NULL,
    who               TEXT NOT NULL,
    at                TEXT NOT NULL,
    journaled         INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX summary_rounds_of ON summary_rounds (project);
CREATE TABLE summary_findings (
    id           TEXT PRIMARY KEY,
    summary      TEXT NOT NULL,
    brand        TEXT NOT NULL,
    seat         TEXT,
    model        TEXT,
    ended        TEXT NOT NULL,
    finding_json TEXT NOT NULL,
    at           TEXT NOT NULL,
    journaled    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX summary_findings_of ON summary_findings (summary, brand);
CREATE TABLE summaries (
    id                TEXT PRIMARY KEY,
    round             TEXT NOT NULL UNIQUE,
    project           TEXT NOT NULL,
    breakdown_version INTEGER NOT NULL,
    tree_rev          INTEGER NOT NULL,
    tree_rev_end      INTEGER NOT NULL,
    rows_json         TEXT NOT NULL,
    headline          TEXT NOT NULL,
    at                TEXT NOT NULL,
    journaled         INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX summaries_of ON summaries (project);
CREATE TABLE summary_goes (
    id      TEXT PRIMARY KEY,
    summary TEXT NOT NULL,
    seen    INTEGER NOT NULL,
    who     TEXT NOT NULL,
    at      TEXT NOT NULL
);
CREATE TABLE team_plans (
    id                TEXT PRIMARY KEY,
    project           TEXT NOT NULL,
    version           INTEGER NOT NULL,
    breakdown_version INTEGER NOT NULL,
    plan_json         TEXT NOT NULL,
    from_ai           INTEGER NOT NULL,
    who               TEXT NOT NULL,
    at                TEXT NOT NULL,
    journaled         INTEGER NOT NULL DEFAULT 0,
    UNIQUE (project, version)
);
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

const TALK_COLS: &[&str] = &["id", "project", "thread_id", "collector", "set_by", "at"];
const POINT_COLS: &[&str] = &[
    "id", "rev", "project", "text", "state", "source", "post_id", "quote", "who", "at",
];
const DRAFT_COLS: &[&str] = &[
    "id",
    "project",
    "version",
    "rows_json",
    "sha256",
    "made_at",
    "journaled",
];
const LOCK_COLS: &[&str] = &[
    "id",
    "project",
    "version",
    "sha256",
    "who",
    "at",
    "journaled",
];
const PUT_COLS: &[&str] = &["id", "project", "point", "rev", "at", "journaled"];

const BREAKDOWN_COLS: &[&str] = &[
    "id",
    "project",
    "version",
    "draft_version",
    "tree_json",
    "rows_skipped_json",
    "who",
    "at",
    "journaled",
];
const ITEM_MARK_COLS: &[&str] = &["id", "item", "kind", "value", "at"];
const PREREQ_COLS: &[&str] = &[
    "id",
    "item",
    "needs",
    "breakdown_version",
    "active",
    "who",
    "at",
];
const DEFER_COLS: &[&str] = &[
    "id", "project", "item", "action", "reason", "parent", "position", "who", "at",
];
const BREAKER_COLS: &[&str] = &["id", "project", "breaker", "set_by", "at"];

const ROUND_COLS: &[&str] = &[
    "id",
    "project",
    "breakdown_version",
    "tree_rev",
    "brands_json",
    "chars",
    "input_text",
    "aib_json",
    "due_unix",
    "who",
    "at",
    "journaled",
];
const FINDING_COLS: &[&str] = &[
    "id",
    "summary",
    "brand",
    "seat",
    "model",
    "ended",
    "finding_json",
    "at",
    "journaled",
];
const SUMMARY_COLS: &[&str] = &[
    "id",
    "round",
    "project",
    "breakdown_version",
    "tree_rev",
    "tree_rev_end",
    "rows_json",
    "headline",
    "at",
    "journaled",
];
const GO_COLS: &[&str] = &["id", "summary", "seen", "who", "at"];
const PLAN_COLS: &[&str] = &[
    "id",
    "project",
    "version",
    "breakdown_version",
    "plan_json",
    "from_ai",
    "who",
    "at",
    "journaled",
];

pub(crate) const APPEND_ONLY: [AppendOnly; 24] = [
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
        table: "project_threads",
        cols: TALK_COLS,
        key: "id = NEW.id",
        since: V_DRAFTS,
    },
    AppendOnly {
        table: "points",
        cols: POINT_COLS,
        key: "id = NEW.id AND rev = NEW.rev",
        since: V_DRAFTS,
    },
    AppendOnly {
        table: "drafts",
        cols: DRAFT_COLS,
        key: "id = NEW.id OR (project = NEW.project AND version = NEW.version)",
        since: V_DRAFTS,
    },
    AppendOnly {
        table: "draft_locks",
        cols: LOCK_COLS,
        key: "id = NEW.id",
        since: V_DRAFTS,
    },
    AppendOnly {
        table: "point_puts",
        cols: PUT_COLS,
        key: "id = NEW.id",
        since: V_DRAFTS,
    },
    AppendOnly {
        table: "breakdowns",
        cols: BREAKDOWN_COLS,
        key: "id = NEW.id OR (project = NEW.project AND version = NEW.version)",
        since: V_SPLIT,
    },
    AppendOnly {
        table: "item_marks",
        cols: ITEM_MARK_COLS,
        key: "id = NEW.id",
        since: V_SPLIT,
    },
    AppendOnly {
        table: "item_prereqs",
        cols: PREREQ_COLS,
        key: "id = NEW.id",
        since: V_SPLIT,
    },
    AppendOnly {
        table: "defers",
        cols: DEFER_COLS,
        key: "id = NEW.id",
        since: V_SPLIT,
    },
    AppendOnly {
        table: "project_breakers",
        cols: BREAKER_COLS,
        key: "id = NEW.id",
        since: V_SPLIT,
    },
    AppendOnly {
        table: "summary_rounds",
        cols: ROUND_COLS,
        key: "id = NEW.id",
        since: V_SUMMARY,
    },
    AppendOnly {
        table: "summary_findings",
        cols: FINDING_COLS,
        key: "id = NEW.id",
        since: V_SUMMARY,
    },
    AppendOnly {
        table: "summaries",
        cols: SUMMARY_COLS,
        key: "id = NEW.id OR round = NEW.round",
        since: V_SUMMARY,
    },
    AppendOnly {
        table: "summary_goes",
        cols: GO_COLS,
        key: "id = NEW.id",
        since: V_SUMMARY,
    },
    AppendOnly {
        table: "team_plans",
        cols: PLAN_COLS,
        key: "id = NEW.id OR (project = NEW.project AND version = NEW.version)",
        since: V_SUMMARY,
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
    // FLOW 4.1: its own step; a file at 6 (no 7 to 9 on this branch) comes straight here
    if from < V_DRAFTS {
        tx.execute_batch(TABLES_DRAFTS)?;
        triggers_of(tx, V_DRAFTS)?;
    }
    // FLOW 5.1.1-5.1.3: its own step, only CREATE TABLE (3.3 r3); 11 and 12 are other branches'
    if from < V_SPLIT {
        tx.execute_batch(TABLES_SPLIT)?;
        triggers_of(tx, V_SPLIT)?;
    }
    // FLOW 5.2: its own step, only CREATE TABLE (3.3 r3); a file at 13 comes straight here
    if from < V_SUMMARY {
        tx.execute_batch(TABLES_SUMMARY)?;
        triggers_of(tx, V_SUMMARY)?;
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
    /// A draft made (version [`V_DRAFTS`]).
    Drafts,
    /// A draft confirmed and locked (version [`V_DRAFTS`]).
    DraftLocks,
    /// A point or its next rev written (version [`V_DRAFTS`], 18992 4.1 r1 L1).
    PointPuts,
    /// A breakdown made (version [`V_SPLIT`]): one row, one event, however many items.
    Breakdowns,
    /// A round of the summary started (version [`V_SUMMARY`]).
    SummaryRounds,
    /// What a brand did in a round (version [`V_SUMMARY`]): ids and how it ended only.
    SummaryFindings,
    /// A round's merged summary (version [`V_SUMMARY`]).
    Summaries,
    /// A version of the team (version [`V_SUMMARY`]).
    TeamPlans,
}

impl FlowTable {
    pub const ALL: [FlowTable; 12] = [
        FlowTable::Projects,
        FlowTable::Tickets,
        FlowTable::Steps,
        FlowTable::SendBacks,
        FlowTable::Drafts,
        FlowTable::DraftLocks,
        FlowTable::PointPuts,
        FlowTable::Breakdowns,
        FlowTable::SummaryRounds,
        FlowTable::SummaryFindings,
        FlowTable::Summaries,
        FlowTable::TeamPlans,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FlowTable::Projects => "projects",
            FlowTable::Tickets => "tickets",
            FlowTable::Steps => "steps",
            FlowTable::SendBacks => "item_sendbacks",
            FlowTable::Drafts => "drafts",
            FlowTable::DraftLocks => "draft_locks",
            FlowTable::PointPuts => "point_puts",
            FlowTable::Breakdowns => "breakdowns",
            FlowTable::SummaryRounds => "summary_rounds",
            FlowTable::SummaryFindings => "summary_findings",
            FlowTable::Summaries => "summaries",
            FlowTable::TeamPlans => "team_plans",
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
    /// FLOW 5.1.1: a claim was filed in the project already: no 重拆 (`already_started`).
    AlreadyStarted,
    /// FLOW 5.1.2: an item of a broken-down tree put under another parent (aeb5c r1: only in
    /// one layer; across is the second version).
    MoveAcrossParents,
    /// FLOW 5.1.3: the item, or one above it, is put aside (先不做) already.
    AlreadyDeferred,
    /// The item is not put aside itself: nothing to bring back.
    NotDeferred,
    /// An item above was put aside by the person: bring that one back first.
    ParentDeferred,
    /// The last major item would be put aside, by itself or by the flow's own 先不做 (aeb5c L1).
    LastMajor,
    /// A ticket on an item put aside, itself or above it (18992 r1 L3).
    ItemDeferred,
    /// An item that is not in the project's tree now (an older breakdown's; 18992 r1 L1).
    NotCurrent,
    /// A breakdown changes the 怎麼試 the person confirmed: that item's key.
    TestsLocked(String),
    /// The 怎麼試 changed since the window was asked.
    TestsChanged,
    /// 要先有 naming the item itself, one above or under it, or one not in the tree now.
    NeedsBad,
    /// 要先有 that goes round: the items of the round, from the item back to it.
    NeedsCycle(Vec<String>),
    /// FLOW 5.2.1: a round of the summary runs in the project already (`summary_running`).
    SummaryRunning,
    /// No such summary.
    SummaryMissing,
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

// ---- FLOW 4.1: the talk, its points and the draft (version V_DRAFTS) ----

/// A point the person said is settled (已定).
pub const POINT_DECIDED: &str = "decided";
/// A point not settled yet (還沒定).
pub const POINT_OPEN: &str = "open";
/// A point left out of this version (這一版不做): not in the draft.
pub const POINT_NOT_THIS: &str = "not_this_version";
/// A point quoting the person's own post in the talk.
pub const SOURCE_HUMAN_POST: &str = "human_post";
/// A point the person wrote on the built-in page.
pub const SOURCE_HUMAN_PAGE: &str = "human_page";
/// An AI's own idea.
pub const SOURCE_AI: &str = "ai_suggest";

/// One row of `project_threads`: the project's thread and its collector from `at` on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TalkRow {
    pub id: String,
    pub project: String,
    pub thread_id: String,
    pub collector: String,
    pub set_by: String,
    pub at: String,
}

/// One rev of a point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointRow {
    pub id: String,
    pub rev: i64,
    pub project: String,
    pub text: String,
    pub state: String,
    pub source: String,
    pub post_id: Option<String>,
    pub quote: Option<String>,
    pub who: String,
    pub at: String,
}

/// A point to write: `after` none is a new point (rev 1), else the rev the caller read (the
/// new row is the next one). `row.rev` is not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPoint {
    pub row: PointRow,
    pub after: Option<i64>,
}

/// One write of a point (18992 4.1 r1 L1): its own row, so its event can say a point moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointPutRow {
    pub id: String,
    pub project: String,
    pub point: String,
    pub rev: i64,
    pub at: String,
}

/// The id of the put that wrote rev `rev` of point `point` (one a rev).
pub fn point_put_id(point: &str, rev: i64) -> String {
    format!("{point}:{rev}")
}

/// How a draft was locked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftLock {
    pub who: String,
    pub at: String,
}

/// One version of a project's draft and its lock, if it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRow {
    pub id: String,
    pub project: String,
    pub version: i64,
    pub rows_json: String,
    pub sha256: String,
    pub made_at: String,
    pub lock: Option<DraftLock>,
}

/// What a draft is made of from the last revs of the points: its rows as JSON and their
/// SHA-256 (aibd's; this crate hashes nothing).
pub type DraftBuild = fn(&[PointRow]) -> (String, String);

/// Why a write of the talk, a point or a draft was refused. Nothing is written, and nothing is
/// kept under the request's key (each is of the moment: the same key may pass later).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TalkRefused {
    ProjectMissing,
    /// The project has no talk yet.
    NoTalk,
    /// The project has its talk already: that row (the caller answers it, 一個專案只一條).
    TalkThere(Box<TalkRow>),
    /// The sender is not the project's collector now.
    NotCollector,
    PointMissing,
    /// The point moved on since the caller read it: its rev now.
    PointStale(i64),
    /// The page agrees only to an AI's idea (its last rev `ai_suggest`).
    NotAnAiPoint,
    /// A seat sends the next rev of a row the person wrote last (the page's own row, or an AI's
    /// idea the person agreed to): the person's decision is the person's (afb95 r1 M1).
    PersonRow,
    /// The same post and quote is a settled point already: its id.
    AlreadyPoint(String),
    DraftMissing,
    /// The version is not the latest, or its hash is not the one sent (確認時看的不是最新那版).
    DraftChanged,
    /// Locked already.
    DraftLocked,
}

/// What a write of the talk, a point or a draft did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Put<T> {
    New(T),
    /// The same key with the same body was answered before: that answer, nothing written.
    Replayed(String),
    /// The same key with another body: nothing written (`idem_conflict`).
    Conflict,
    Refused(TalkRefused),
}

// ---- FLOW 5.1.1-5.1.3: the breakdown, its order and 先不做 (version V_SPLIT) ----

/// The four layers as item levels (5.1.1): 總綱, 大項目, 小項目, 任務.
pub const LEVEL_OUTLINE: i64 = 1;
pub const LEVEL_MAJOR: i64 = 2;
pub const LEVEL_MINOR: i64 = 3;
pub const LEVEL_TASK: i64 = 4;
/// How deep a broken-down tree goes (a task); a tree by hand stays at [`ITEM_LEVEL_MAX`].
pub const SPLIT_LEVEL_MAX: i64 = LEVEL_TASK;
/// [`MarkRow::kind`]: the breakdown version an item is of (its value; 18992 r1 L1).
pub const MARK_FROM_BREAKDOWN: &str = "from_breakdown";
/// The key the AI gave the item (a 重拆 keeps a confirmed 怎麼試 under the same key).
pub const MARK_SPLIT_KEY: &str = "split_key";
/// More than three lines of 怎麼試: taken and marked (5.1.1 第 4 條, never refused for it).
pub const MARK_TOO_BIG: &str = "too_big";
/// The person confirmed the item's 怎麼試 in the owner's window (its value: the hash bound).
pub const MARK_TESTS_LOCKED: &str = "how_to_test_locked";
/// [`DeferRow::action`]: 先不做 and 加回來.
pub const DEFER: &str = "defer";
pub const UNDEFER: &str = "undefer";
/// `who` of a 先不做 the flow writes itself (every task of a small item put aside).
pub const BY_FLOW: &str = "system:flow";
/// The reason of that 先不做, a code (the page has the words, R22): 任務都先不做.
pub const WHY_ALL_TASKS: &str = "all_tasks_deferred";
/// The reason of an item brought back with the task under it (aeb5c r1 M3): 加回任務帶回上層.
pub const WHY_WITH_TASK: &str = "back_with_task";

/// One item of a breakdown as aibd checked it: `parent` an id of the same breakdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitItem {
    pub id: String,
    pub key: String,
    pub parent: Option<String>,
    pub level: i64,
    pub name: String,
    pub how_to_test: String,
    pub est_min: Option<i64>,
    pub too_big: bool,
}

/// A breakdown to write in one transaction (18992 r1 L2): its items in their order (siblings
/// are placed 1, 2, … in it) and its 要先有, `(item, needs)` ids of this breakdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBreakdown {
    pub id: String,
    pub project: String,
    pub draft_version: i64,
    pub tree_json: String,
    pub rows_skipped_json: String,
    pub who: String,
    pub at: String,
    pub items: Vec<SplitItem>,
    pub needs: Vec<(String, String)>,
}

/// One version of a project's breakdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakdownRow {
    pub id: String,
    pub project: String,
    pub version: i64,
    pub draft_version: i64,
    pub tree_json: String,
    pub rows_skipped_json: String,
    pub who: String,
    pub at: String,
}

/// One mark of an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkRow {
    pub item: String,
    pub kind: String,
    pub value: String,
    pub at: String,
}

/// One row of an item's 要先有: `item` waits for `needs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrereqRow {
    pub id: String,
    pub item: String,
    pub needs: String,
    pub breakdown_version: i64,
    pub active: bool,
    pub who: String,
    pub at: String,
}

/// One 先不做 or 加回來 of an item, with the parent and place it had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeferRow {
    pub id: String,
    pub project: String,
    pub item: String,
    pub action: String,
    pub reason: Option<String>,
    pub parent: Option<String>,
    pub position: i64,
    pub who: String,
    pub at: String,
}

/// The seat that breaks a project's draft from `at` on (`breaker` is `seat:<id>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakerRow {
    pub id: String,
    pub project: String,
    pub breaker: String,
    pub set_by: String,
    pub at: String,
}

/// A 先不做 (5.1.3) at the tree_rev read: the item, the person's reason, and the running spans
/// of the tasks it puts aside, ended in its own transaction (18992 r1 L3: aibd ends them, it
/// does not wait for the AI). Each row after the first is `<id>.<n>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeferAct {
    pub id: String,
    pub item: String,
    pub reason: Option<String>,
    pub tree_rev: i64,
    pub who: String,
    pub close: Vec<SpanClose>,
}

/// A 加回來 at the tree_rev read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndeferAct {
    pub id: String,
    pub item: String,
    pub tree_rev: i64,
    pub who: String,
}

/// A 要先有 named (`active`) or taken off by the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrereqSet {
    pub id: String,
    pub item: String,
    pub needs: String,
    pub active: bool,
    pub who: String,
}

/// 確認怎麼試: the item's 怎麼試 as the window showed it, and the hash the window bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestsLock {
    pub id: String,
    pub item: String,
    pub how_to_test: String,
    pub sha256: String,
}

/// The tree now and what 5.1 keeps beside it, read at one moment: the latest breakdown and
/// every version's number, the marks of the items now, the 要先有 in force, every 先不做 and
/// 加回來 of the items now (in the order written), the breaker row in force and whether a
/// claim was filed (重拆 is closed then).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitView {
    pub project: ProjectRow,
    pub breakdown: Option<BreakdownRow>,
    pub versions: Vec<i64>,
    pub items: Vec<ItemRow>,
    pub marks: Vec<MarkRow>,
    pub prereqs: Vec<PrereqRow>,
    pub defers: Vec<DeferRow>,
    pub breaker: Option<BreakerRow>,
    pub started: bool,
}

/// A round in 要先有 (`(item, needs)` edges), from an item back to it; none when there is no
/// round. Pure, so aibd checks a breakdown's keys with it before anything is written.
pub fn needs_cycle(edges: &[(String, String)]) -> Option<Vec<String>> {
    let mut next: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (a, b) in edges {
        next.entry(a.as_str()).or_default().push(b.as_str());
    }
    for &start in next.keys() {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut paths: Vec<Vec<&str>> = vec![vec![start]];
        while let Some(path) = paths.pop() {
            let Some(&at) = path.last() else {
                continue;
            };
            for &n in next.get(at).map(Vec::as_slice).unwrap_or_default() {
                if n == start {
                    let mut round: Vec<String> = path.iter().map(|s| (*s).to_owned()).collect();
                    round.push(start.to_owned());
                    return Some(round);
                }
                if seen.insert(n) {
                    let mut longer = path.clone();
                    longer.push(n);
                    paths.push(longer);
                }
            }
        }
    }
    None
}

/// Whether `id` or an item above it is in `out` (`now` the tree now).
fn is_out(now: &[ItemRow], out: &[String], id: &str) -> bool {
    let mut at = Some(id.to_owned());
    let mut steps = 0;
    while let Some(x) = at {
        if out.contains(&x) {
            return true;
        }
        steps += 1;
        if steps > SPLIT_LEVEL_MAX {
            return false;
        }
        at = now.iter().find(|i| i.id == x).and_then(|i| i.parent.clone());
    }
    false
}

/// How many major items are not put aside, themselves or above, with `out` put aside.
fn majors_left(now: &[ItemRow], out: &[String]) -> usize {
    now.iter()
        .filter(|i| i.level == LEVEL_MAJOR && !is_out(now, out, &i.id))
        .count()
}

/// The ids under `parent` in the tree now, by place (`now` is read by level, parent, place).
fn current_siblings_of(now: &[ItemRow], parent: Option<&str>) -> Vec<String> {
    now.iter()
        .filter(|i| i.parent.as_deref() == parent)
        .map(|i| i.id.clone())
        .collect()
}

/// 5.1.3: what one 先不做 of `item` puts aside: the item, then each item above it whose every
/// child is then aside (the flow's own 先不做, [`BY_FLOW`]: 任務都先不做). `None` when a
/// broken-down tree would have no major item left, the flow's own 先不做 counted too (aeb5c r1
/// L1); `aside` are the ids put aside themselves now.
fn defer_plan(now: &[ItemRow], aside: &[String], item: &str, split: bool) -> Option<Vec<String>> {
    let mut out: Vec<String> = aside.to_vec();
    out.push(item.to_owned());
    let mut plan = vec![item.to_owned()];
    let mut at = item.to_owned();
    while let Some(up) = now.iter().find(|i| i.id == at).and_then(|i| i.parent.clone()) {
        let kids = current_siblings_of(now, Some(up.as_str()));
        if out.contains(&up) || !kids.iter().all(|k| out.contains(k)) {
            break;
        }
        out.push(up.clone());
        plan.push(up.clone());
        at = up;
    }
    if split && majors_left(now, aside) > 0 && majors_left(now, &out) == 0 {
        return None;
    }
    Some(plan)
}

// ---- FLOW 5.2.1, 5.2.2, 5.2.4: the summary and the team (version V_SUMMARY) ----

/// [`FindingRow::ended`]: the brand's seat is named and reads now (the brand's first row).
pub const ENDED_READING: &str = "reading";
/// Its reply had the shape and was checked: `finding_json` has the findings taken and refused.
pub const ENDED_REPLIED: &str = "replied";
/// Its reply was not the shape, too long or too many (回的讀不懂; 18992 r2 N1): not retried.
pub const ENDED_UNREADABLE: &str = "unreadable";
/// No reply before the round's time (逾時): its seat closed.
pub const ENDED_TIMEOUT: &str = "timeout";
/// The page could not open a seat of the brand (沒開).
pub const ENDED_NOT_OPENED: &str = "not_opened";
/// Its seat stopped or could not start before it replied.
pub const ENDED_FAILED: &str = "failed";
/// [`SummaryRow::headline`]: some row with a fix says the order should change first.
pub const HEADLINE_CHANGE: &str = "change";
/// No such row: 順序可以.
pub const HEADLINE_OK: &str = "ok";

/// One round of reading (產生總結): what it started from and what every seat of it is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryRound {
    pub id: String,
    pub project: String,
    pub breakdown_version: i64,
    pub tree_rev: i64,
    pub brands_json: String,
    pub chars: i64,
    pub input_text: String,
    pub aib_json: String,
    pub due_unix: i64,
    pub who: String,
    pub at: String,
}

/// What a brand did in a round, as aibd recorded it (R33).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindingRow {
    pub id: String,
    /// The round's id.
    pub summary: String,
    pub brand: String,
    pub seat: Option<String>,
    pub model: Option<String>,
    pub ended: String,
    pub finding_json: String,
    pub at: String,
}

/// A round's merged summary, written once every brand ended: the tree_rev it started at and
/// the one at its end (aeb5c r3b N1: not the same, the page says 順序改過了).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryRow {
    pub id: String,
    pub round: String,
    pub project: String,
    pub breakdown_version: i64,
    pub tree_rev: i64,
    pub tree_rev_end: i64,
    pub rows_json: String,
    pub headline: String,
    pub at: String,
}

/// What aibd merged; the rest of [`SummaryRow`] is read from the round and the project in the
/// write's own transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSummary {
    pub id: String,
    pub round: String,
    pub rows_json: String,
    pub headline: String,
    pub at: String,
}

/// 「還是照這樣開始」: the person saw `seen` rows and starts as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoRow {
    pub id: String,
    pub summary: String,
    pub seen: i64,
    pub who: String,
    pub at: String,
}

/// A team to write as the project's next version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTeamPlan {
    pub id: String,
    pub project: String,
    pub breakdown_version: i64,
    pub plan_json: String,
    pub from_ai: bool,
    pub who: String,
    pub at: String,
}

/// One version of a project's team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamPlanRow {
    pub id: String,
    pub project: String,
    pub version: i64,
    pub breakdown_version: i64,
    pub plan_json: String,
    pub from_ai: bool,
    pub who: String,
    pub at: String,
}

/// A project's rounds, their brands' rows, its summaries and their 照這樣開始, read at one
/// moment (each in the order written).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryView {
    pub project: ProjectRow,
    pub rounds: Vec<SummaryRound>,
    pub findings: Vec<FindingRow>,
    pub summaries: Vec<SummaryRow>,
    pub goes: Vec<GoRow>,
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

fn insert_talk(tx: &Transaction<'_>, t: &TalkRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO project_threads (id, project, thread_id, collector, set_by, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![t.id, t.project, t.thread_id, t.collector, t.set_by, t.at],
    )
}

const TALK_SELECT: &str =
    "SELECT id, project, thread_id, collector, set_by, at FROM project_threads";

fn talk_from(r: &Row<'_>) -> rusqlite::Result<TalkRow> {
    Ok(TalkRow {
        id: r.get(0)?,
        project: r.get(1)?,
        thread_id: r.get(2)?,
        collector: r.get(3)?,
        set_by: r.get(4)?,
        at: r.get(5)?,
    })
}

/// The project's talk in force: its last row.
fn talk_in(c: &Connection, project: &str) -> rusqlite::Result<Option<TalkRow>> {
    c.query_row(
        &format!("{TALK_SELECT} WHERE project = ?1 ORDER BY rowid DESC LIMIT 1"),
        params![project],
        talk_from,
    )
    .optional()
}

const POINT_SELECT: &str = "SELECT p.id, p.rev, p.project, p.text, p.state, p.source, p.post_id, \
                            p.quote, p.who, p.at FROM points p";

fn point_from(r: &Row<'_>) -> rusqlite::Result<PointRow> {
    Ok(PointRow {
        id: r.get(0)?,
        rev: r.get(1)?,
        project: r.get(2)?,
        text: r.get(3)?,
        state: r.get(4)?,
        source: r.get(5)?,
        post_id: r.get(6)?,
        quote: r.get(7)?,
        who: r.get(8)?,
        at: r.get(9)?,
    })
}

/// The point's last rev.
fn point_in(c: &Connection, id: &str) -> rusqlite::Result<Option<PointRow>> {
    c.query_row(
        &format!("{POINT_SELECT} WHERE p.id = ?1 ORDER BY p.rev DESC LIMIT 1"),
        params![id],
        point_from,
    )
    .optional()
}

/// The last rev of each point of the project, in the order the points were first written.
fn points_in(c: &Connection, project: &str) -> rusqlite::Result<Vec<PointRow>> {
    let mut st = c.prepare(&format!(
        "{POINT_SELECT} WHERE p.project = ?1
           AND p.rev = (SELECT MAX(q.rev) FROM points q WHERE q.id = p.id)
         ORDER BY (SELECT MIN(f.rowid) FROM points f WHERE f.id = p.id)"
    ))?;
    let rows = st.query_map(params![project], point_from)?;
    rows.collect()
}

const DRAFT_SELECT: &str = "SELECT d.id, d.project, d.version, d.rows_json, d.sha256, d.made_at, \
                            l.who, l.at FROM drafts d LEFT JOIN draft_locks l ON l.id = d.id";

fn draft_from(r: &Row<'_>) -> rusqlite::Result<DraftRow> {
    let who: Option<String> = r.get(6)?;
    let at: Option<String> = r.get(7)?;
    Ok(DraftRow {
        id: r.get(0)?,
        project: r.get(1)?,
        version: r.get(2)?,
        rows_json: r.get(3)?,
        sha256: r.get(4)?,
        made_at: r.get(5)?,
        lock: who.zip(at).map(|(who, at)| DraftLock { who, at }),
    })
}

fn draft_in(c: &Connection, project: &str, version: i64) -> rusqlite::Result<Option<DraftRow>> {
    c.query_row(
        &format!("{DRAFT_SELECT} WHERE d.project = ?1 AND d.version = ?2"),
        params![project, version],
        draft_from,
    )
    .optional()
}

/// The project's latest draft version (0: none yet).
fn last_version_in(c: &Connection, project: &str) -> rusqlite::Result<i64> {
    c.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM drafts WHERE project = ?1",
        params![project],
        |r| r.get(0),
    )
}

/// The same key sent before, for the talk's writes: its first answer, or `Conflict`.
fn replay_put<T>(c: &Connection, key: &ReqKey) -> rusqlite::Result<Option<Put<T>>> {
    Ok(match seen_in(c, &key.who, &key.req_key)? {
        None => None,
        Some((kept_sha, answer)) if kept_sha == key.body_sha => Some(Put::Replayed(answer)),
        Some(_) => Some(Put::Conflict),
    })
}

// ---- FLOW 5.1.1-5.1.3 (version V_SPLIT) ----

const BREAKDOWN_SELECT: &str = "SELECT id, project, version, draft_version, tree_json, \
                                rows_skipped_json, who, at FROM breakdowns";

fn breakdown_from(r: &Row<'_>) -> rusqlite::Result<BreakdownRow> {
    Ok(BreakdownRow {
        id: r.get(0)?,
        project: r.get(1)?,
        version: r.get(2)?,
        draft_version: r.get(3)?,
        tree_json: r.get(4)?,
        rows_skipped_json: r.get(5)?,
        who: r.get(6)?,
        at: r.get(7)?,
    })
}

/// The project's latest breakdown version; none: never broken down.
fn latest_split_in(c: &Connection, project: &str) -> rusqlite::Result<Option<i64>> {
    c.query_row(
        "SELECT MAX(version) FROM breakdowns WHERE project = ?1",
        params![project],
        |r| r.get(0),
    )
}

/// Which items of a project are its tree now (18992 r1 L1): ?1 the project, ?2 its latest
/// breakdown version as text (NULL: never broken down, every item), ?3 [`MARK_FROM_BREAKDOWN`].
/// An item added by hand after a breakdown is marked with that version, so it is here too.
const CURRENT_WHERE: &str = "project = ?1 AND (?2 IS NULL OR EXISTS (SELECT 1 FROM item_marks m
     WHERE m.item = items.id AND m.kind = ?3 AND m.value = ?2))";

/// **The tree now**, the one function every reader of it uses (18992 r1 L1: the tree read, a
/// claim, 5.2's order): the latest breakdown's items and those added by hand after it, or every
/// item of a project never broken down; by level, parent and place, with their lines.
fn current_items_in(c: &Connection, project: &str) -> rusqlite::Result<Vec<ItemRow>> {
    let latest = latest_split_in(c, project)?.map(|v| v.to_string());
    let mut st = c.prepare(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE {CURRENT_WHERE} ORDER BY level, parent, ord, rowid"
    ))?;
    let rows = st.query_map(params![project, latest, MARK_FROM_BREAKDOWN], item_from)?;
    let mut items = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    for it in &mut items {
        it.tests = lines_in(c, &it.id)?;
    }
    Ok(items)
}

/// Whether a claim was filed in the project (重拆 is closed then: 409 `already_started`).
fn started_in(c: &Connection, project: &str) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS (SELECT 1 FROM tickets WHERE project = ?1 AND kind = ?2)",
        params![project, TicketKind::Claim.as_str()],
        |r| r.get(0),
    )
}

fn mark_in(
    tx: &Transaction<'_>,
    id: &str,
    item: &str,
    kind: &str,
    value: &str,
    at: &str,
) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO item_marks (id, item, kind, value, at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, item, kind, value, at],
    )
}

/// The 怎麼試 and lock hash of the item of version `latest` the AI keyed `key`, when the person
/// confirmed it (5.1.1 第 2 條).
fn locked_by_key_in(
    c: &Connection,
    project: &str,
    latest: Option<i64>,
    key: &str,
) -> rusqlite::Result<Option<(String, String)>> {
    let Some(v) = latest else {
        return Ok(None);
    };
    c.query_row(
        "SELECT i.how_to_test, l.value FROM items i
           JOIN item_marks k ON k.item = i.id AND k.kind = ?3 AND k.value = ?4
           JOIN item_marks f ON f.item = i.id AND f.kind = ?5 AND f.value = ?2
           JOIN item_marks l ON l.item = i.id AND l.kind = ?6
          WHERE i.project = ?1 ORDER BY l.rowid DESC LIMIT 1",
        params![
            project,
            v.to_string(),
            MARK_SPLIT_KEY,
            key,
            MARK_FROM_BREAKDOWN,
            MARK_TESTS_LOCKED
        ],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

const DEFER_SELECT: &str =
    "SELECT id, project, item, action, reason, parent, position, who, at FROM defers";

fn defer_from(r: &Row<'_>) -> rusqlite::Result<DeferRow> {
    Ok(DeferRow {
        id: r.get(0)?,
        project: r.get(1)?,
        item: r.get(2)?,
        action: r.get(3)?,
        reason: r.get(4)?,
        parent: r.get(5)?,
        position: r.get(6)?,
        who: r.get(7)?,
        at: r.get(8)?,
    })
}

fn insert_defer(tx: &Transaction<'_>, d: &DeferRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO defers (id, project, item, action, reason, parent, position, who, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            d.id, d.project, d.item, d.action, d.reason, d.parent, d.position, d.who, d.at
        ],
    )
}

/// The item's last 先不做 or 加回來 when it is a 先不做: the item is put aside itself.
fn deferred_in(c: &Connection, item: &str) -> rusqlite::Result<Option<DeferRow>> {
    let last = c
        .query_row(
            &format!("{DEFER_SELECT} WHERE item = ?1 ORDER BY rowid DESC LIMIT 1"),
            params![item],
            defer_from,
        )
        .optional()?;
    Ok(last.filter(|d| d.action == DEFER))
}

/// Whether the item or one above it is put aside (先不做).
fn aside_in(c: &Connection, item: &str) -> rusqlite::Result<bool> {
    let mut at = Some(item.to_owned());
    let mut steps = 0;
    while let Some(id) = at {
        if deferred_in(c, &id)?.is_some() {
            return Ok(true);
        }
        steps += 1;
        if steps > SPLIT_LEVEL_MAX {
            return Ok(false);
        }
        at = c
            .query_row(PARENT_OF, params![id], |r| r.get::<_, Option<String>>(0))
            .optional()?
            .flatten();
    }
    Ok(false)
}

/// 18992 r1 L3 and L1: no ticket on an item put aside (itself or above it), and a claim only on
/// an item of the tree now.
fn split_bar_in(
    c: &Connection,
    item: &ItemRow,
    kind: TicketKind,
) -> rusqlite::Result<Option<FlowRefused>> {
    if aside_in(c, &item.id)? {
        return Ok(Some(FlowRefused::ItemDeferred));
    }
    if kind == TicketKind::Claim {
        let now = current_items_in(c, &item.project)?;
        if !now.iter().any(|i| i.id == item.id) {
            return Ok(Some(FlowRefused::NotCurrent));
        }
    }
    Ok(None)
}

/// The place (1 the first) of `id` among `sibs`; past the last when it is not there.
fn place_of(sibs: &[String], id: &str) -> i64 {
    let at = sibs.iter().position(|s| s.as_str() == id).unwrap_or(sibs.len());
    i64::try_from(at).map_or(i64::MAX, |n| n + 1)
}

/// Put `id` at `position` (1 the first; past the last, the last) among `sibs` and place them
/// 1, 2, … again.
fn put_at_in(
    tx: &Transaction<'_>,
    mut sibs: Vec<String>,
    id: &str,
    position: i64,
) -> rusqlite::Result<()> {
    sibs.retain(|s| s.as_str() != id);
    let at = usize::try_from(position.saturating_sub(1)).unwrap_or(0);
    let at = at.min(sibs.len());
    sibs.insert(at, id.to_owned());
    number_places(tx, &sibs)
}

/// The project's tree changed: its tree_rev moves on.
fn tree_moved_in(tx: &Transaction<'_>, project: &str) -> rusqlite::Result<usize> {
    tx.execute(
        "UPDATE projects SET tree_rev = tree_rev + 1 WHERE id = ?1",
        params![project],
    )
}

const PREREQ_SELECT: &str = "SELECT p.id, p.item, p.needs, p.breakdown_version, p.active, p.who, \
                             p.at FROM item_prereqs p";

fn prereq_from(r: &Row<'_>) -> rusqlite::Result<PrereqRow> {
    Ok(PrereqRow {
        id: r.get(0)?,
        item: r.get(1)?,
        needs: r.get(2)?,
        breakdown_version: r.get(3)?,
        active: r.get::<_, i64>(4)? != 0,
        who: r.get(5)?,
        at: r.get(6)?,
    })
}

/// The 要先有 in force among the items of `now`: each (item, needs)'s last row, when active.
fn prereqs_now_in(c: &Connection, now: &[ItemRow]) -> rusqlite::Result<Vec<PrereqRow>> {
    let mut st = c.prepare(&format!(
        "{PREREQ_SELECT} WHERE p.active = 1
           AND p.rowid = (SELECT MAX(q.rowid) FROM item_prereqs q
                          WHERE q.item = p.item AND q.needs = p.needs)
         ORDER BY p.rowid"
    ))?;
    let rows = st.query_map([], prereq_from)?;
    let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    let here = |id: &str| now.iter().any(|i| i.id == id);
    Ok(all
        .into_iter()
        .filter(|p| here(&p.item) && here(&p.needs))
        .collect())
}

const BREAKER_SELECT: &str = "SELECT id, project, breaker, set_by, at FROM project_breakers";

fn breaker_from(r: &Row<'_>) -> rusqlite::Result<BreakerRow> {
    Ok(BreakerRow {
        id: r.get(0)?,
        project: r.get(1)?,
        breaker: r.get(2)?,
        set_by: r.get(3)?,
        at: r.get(4)?,
    })
}

/// The project's breaker row in force (its last), if the page ever named one.
fn breaker_in(c: &Connection, project: &str) -> rusqlite::Result<Option<BreakerRow>> {
    c.query_row(
        &format!("{BREAKER_SELECT} WHERE project = ?1 ORDER BY rowid DESC LIMIT 1"),
        params![project],
        breaker_from,
    )
    .optional()
}

// ---- FLOW 5.2 (version V_SUMMARY) ----

const ROUND_SELECT: &str = "SELECT id, project, breakdown_version, tree_rev, brands_json, chars, \
                            input_text, aib_json, due_unix, who, at FROM summary_rounds";

fn round_from(r: &Row<'_>) -> rusqlite::Result<SummaryRound> {
    Ok(SummaryRound {
        id: r.get(0)?,
        project: r.get(1)?,
        breakdown_version: r.get(2)?,
        tree_rev: r.get(3)?,
        brands_json: r.get(4)?,
        chars: r.get(5)?,
        input_text: r.get(6)?,
        aib_json: r.get(7)?,
        due_unix: r.get(8)?,
        who: r.get(9)?,
        at: r.get(10)?,
    })
}

fn round_in(c: &Connection, id: &str) -> rusqlite::Result<Option<SummaryRound>> {
    c.query_row(
        &format!("{ROUND_SELECT} WHERE id = ?1"),
        params![id],
        round_from,
    )
    .optional()
}

/// The project's round running now (no summary yet), if any (5.2.1: one at a time).
fn running_in(c: &Connection, project: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT r.id FROM summary_rounds r WHERE r.project = ?1
            AND NOT EXISTS (SELECT 1 FROM summaries s WHERE s.round = r.id)
          ORDER BY r.rowid DESC LIMIT 1",
        params![project],
        |r| r.get(0),
    )
    .optional()
}

const FINDING_SELECT: &str = "SELECT id, summary, brand, seat, model, ended, finding_json, at \
                              FROM summary_findings";

fn finding_from(r: &Row<'_>) -> rusqlite::Result<FindingRow> {
    Ok(FindingRow {
        id: r.get(0)?,
        summary: r.get(1)?,
        brand: r.get(2)?,
        seat: r.get(3)?,
        model: r.get(4)?,
        ended: r.get(5)?,
        finding_json: r.get(6)?,
        at: r.get(7)?,
    })
}

fn findings_in(c: &Connection, round: &str) -> rusqlite::Result<Vec<FindingRow>> {
    let mut st = c.prepare(&format!(
        "{FINDING_SELECT} WHERE summary = ?1
         ORDER BY rowid"
    ))?;
    let rows = st.query_map(params![round], finding_from)?;
    rows.collect()
}

const SUMMARY_SELECT: &str = "SELECT id, round, project, breakdown_version, tree_rev, \
                              tree_rev_end, rows_json, headline, at FROM summaries";

fn summary_from(r: &Row<'_>) -> rusqlite::Result<SummaryRow> {
    Ok(SummaryRow {
        id: r.get(0)?,
        round: r.get(1)?,
        project: r.get(2)?,
        breakdown_version: r.get(3)?,
        tree_rev: r.get(4)?,
        tree_rev_end: r.get(5)?,
        rows_json: r.get(6)?,
        headline: r.get(7)?,
        at: r.get(8)?,
    })
}

const GO_SELECT: &str = "SELECT id, summary, seen, who, at FROM summary_goes";

fn go_from(r: &Row<'_>) -> rusqlite::Result<GoRow> {
    Ok(GoRow {
        id: r.get(0)?,
        summary: r.get(1)?,
        seen: r.get(2)?,
        who: r.get(3)?,
        at: r.get(4)?,
    })
}

const PLAN_SELECT: &str = "SELECT id, project, version, breakdown_version, plan_json, from_ai, \
                           who, at FROM team_plans";

fn plan_from(r: &Row<'_>) -> rusqlite::Result<TeamPlanRow> {
    Ok(TeamPlanRow {
        id: r.get(0)?,
        project: r.get(1)?,
        version: r.get(2)?,
        breakdown_version: r.get(3)?,
        plan_json: r.get(4)?,
        from_ai: r.get::<_, i64>(5)? != 0,
        who: r.get(6)?,
        at: r.get(7)?,
    })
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
            // FLOW 5.1: a broken-down tree has four layers, and an item added by hand to it is of
            // its latest version (18992 r1 L1: in the tree now)
            let split = latest_split_in(&tx, &it.project)?;
            let deepest = if split.is_some() {
                SPLIT_LEVEL_MAX
            } else {
                ITEM_LEVEL_MAX
            };
            if level > deepest {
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
            if let Some(v) = split {
                let id = format!("{}:{MARK_FROM_BREAKDOWN}", it.id);
                mark_in(&tx, &id, &it.id, MARK_FROM_BREAKDOWN, &v.to_string(), &key.at)?;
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
            // FLOW 5.1.2: a broken-down tree changes order in one layer only (aeb5c r1 同意只同層;
            // across parents is the second version)
            if latest_split_in(&tx, &item.project)?.is_some() {
                if m.parent != item.parent {
                    return refused(tx, &key, keep, FlowRefused::MoveAcrossParents);
                }
                let now = current_items_in(&tx, &item.project)?;
                let sibs = current_siblings_of(&now, item.parent.as_deref());
                put_at_in(&tx, sibs, &item.id, m.position)?;
                tree_moved_in(&tx, &item.project)?;
                let row = item_in(&tx, &item.id)?.ok_or(StoreError::Invalid("item not moved"))?;
                keep_in(&tx, &key, &answer(&row))?;
                tx.commit()?;
                return Ok(Wrote::New(row));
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
            // FLOW 5.1 (18992 r1 L3, L1): nothing on a task put aside; a claim on the tree now only
            if let Some(r) = split_bar_in(&tx, &item, t.kind)? {
                return refused(tx, &key, keep, r);
            }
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

    /// A project and the items of its tree now ([`current_items_in`], 18992 5.1 r1 L1: after
    /// 重拆 the latest version's, never two versions at once) with their lines, read in one
    /// transaction (the tree_rev and the items are of the same moment); none for no such
    /// project.
    pub fn tree(&self, project: &str) -> Result<Option<Tree>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let Some(p) = project_in(&tx, project)? else {
            return Ok(None);
        };
        let items = current_items_in(&tx, project)?;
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
    /// send-back is the review's own): all of it, or (`false`) none, as [`StepWrite`] says. A
    /// task put aside (5.1.3) moves no step until it is brought back (18992 5.1 r1 L3).
    pub fn move_step(&self, w: StepWrite) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if aside_in(&tx, &w.step.item)? {
                return Ok(false);
            }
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

    // ---- FLOW 4.1: the talk, its points and the draft (version V_DRAFTS) ----

    /// The project's talk in force (its last row), if it has one.
    pub fn talk(&self, project: &str) -> Result<Option<TalkRow>> {
        let c = self.read()?;
        Ok(talk_in(&c, project)?)
    }

    /// Write the project's talk once (一個專案只一條): a project with one already is
    /// `TalkThere` with it, nothing written; `TalkRow::project` must be a project.
    pub fn open_talk(
        &self,
        t: TalkRow,
        key: ReqKey,
        answer: fn(&TalkRow) -> String,
    ) -> Result<Put<TalkRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay_put(&tx, &key)? {
                return Ok(w);
            }
            if project_in(&tx, &t.project)?.is_none() {
                return Ok(Put::Refused(TalkRefused::ProjectMissing));
            }
            if let Some(there) = talk_in(&tx, &t.project)? {
                return Ok(Put::Refused(TalkRefused::TalkThere(Box::new(there))));
            }
            insert_talk(&tx, &t)?;
            keep_in(&tx, &key, &answer(&t))?;
            tx.commit()?;
            Ok(Put::New(t))
        })
    }

    /// Name another collector: a new row with the talk's own thread (`t.thread_id` is not
    /// read). No talk yet: `NoTalk`.
    pub fn set_collector(
        &self,
        mut t: TalkRow,
        key: ReqKey,
        answer: fn(&TalkRow) -> String,
    ) -> Result<Put<TalkRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay_put(&tx, &key)? {
                return Ok(w);
            }
            let Some(now) = talk_in(&tx, &t.project)? else {
                return Ok(Put::Refused(TalkRefused::NoTalk));
            };
            t.thread_id = now.thread_id;
            insert_talk(&tx, &t)?;
            keep_in(&tx, &key, &answer(&t))?;
            tx.commit()?;
            Ok(Put::New(t))
        })
    }

    /// Write a point, or its next rev. `collector`: the seat sending it, which must still be the
    /// project's collector in this transaction (none: the page), and never writes the next rev
    /// of a row whose last rev is the person's (`PersonRow`). A rev is written only on the
    /// rev read (`PointStale` else); the page's 同意 (`ai_suggest` made `decided`) only on an
    /// AI's idea; a settled point quoting a post and words another point already settles is
    /// `AlreadyPoint` with that point's id.
    pub fn put_point(
        &self,
        p: NewPoint,
        collector: Option<String>,
        key: ReqKey,
        answer: fn(&PointRow) -> String,
    ) -> Result<Put<PointRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay_put(&tx, &key)? {
                return Ok(w);
            }
            let mut row = p.row;
            let Some(talk) = talk_in(&tx, &row.project)? else {
                return Ok(Put::Refused(TalkRefused::NoTalk));
            };
            let from_seat = collector.is_some();
            if collector.is_some_and(|s| s != talk.collector) {
                return Ok(Put::Refused(TalkRefused::NotCollector));
            }
            row.rev = 1;
            if let Some(read) = p.after {
                let now = point_in(&tx, &row.id)?.filter(|n| n.project == row.project);
                let Some(now) = now else {
                    return Ok(Put::Refused(TalkRefused::PointMissing));
                };
                if now.rev != read {
                    return Ok(Put::Refused(TalkRefused::PointStale(now.rev)));
                }
                // afb95 r1 M1: a seat changes or drops no row the person wrote last
                if from_seat && now.who == PERSON {
                    return Ok(Put::Refused(TalkRefused::PersonRow));
                }
                let agrees = row.source == SOURCE_AI && row.state == POINT_DECIDED;
                if agrees && now.source != SOURCE_AI {
                    return Ok(Put::Refused(TalkRefused::NotAnAiPoint));
                }
                row.rev = now.rev + 1;
            } else if point_in(&tx, &row.id)?.is_some() {
                return Ok(Put::Refused(TalkRefused::PointMissing));
            }
            if row.state == POINT_DECIDED && row.source == SOURCE_HUMAN_POST {
                let same = points_in(&tx, &row.project)?.into_iter().find(|o| {
                    o.id != row.id
                        && o.state == POINT_DECIDED
                        && o.post_id == row.post_id
                        && o.quote == row.quote
                });
                if let Some(o) = same {
                    return Ok(Put::Refused(TalkRefused::AlreadyPoint(o.id)));
                }
            }
            tx.execute(
                "INSERT INTO points (id, rev, project, text, state, source, post_id, quote, who,
                                     at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    row.id,
                    row.rev,
                    row.project,
                    row.text,
                    row.state,
                    row.source,
                    row.post_id,
                    row.quote,
                    row.who,
                    row.at
                ],
            )?;
            // 18992 4.1 r1 L1: the put's own row, whose event tells the page to read again
            tx.execute(
                "INSERT INTO point_puts (id, project, point, rev, at, journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                params![
                    point_put_id(&row.id, row.rev),
                    row.project,
                    row.id,
                    row.rev,
                    row.at
                ],
            )?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Put::New(row))
        })
    }

    /// The last rev of each point of the project, in the order the points were first written.
    pub fn points(&self, project: &str) -> Result<Vec<PointRow>> {
        let c = self.read()?;
        Ok(points_in(&c, project)?)
    }

    /// Every rev of a point, oldest first (an old rev stays readable).
    pub fn point_revs(&self, id: &str) -> Result<Vec<PointRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{POINT_SELECT} WHERE p.id = ?1 ORDER BY p.rev"))?;
        let rows = st.query_map(params![id], point_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Make the project's next draft version from the last rev of each point, as `build` makes
    /// its rows (`journaled` 0: its event follows). `d.version`, `rows_json` and `sha256` are
    /// not read; `d.lock` neither.
    pub fn make_draft(
        &self,
        mut d: DraftRow,
        key: ReqKey,
        build: DraftBuild,
        answer: fn(&DraftRow) -> String,
    ) -> Result<Put<DraftRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay_put(&tx, &key)? {
                return Ok(w);
            }
            if project_in(&tx, &d.project)?.is_none() {
                return Ok(Put::Refused(TalkRefused::ProjectMissing));
            }
            let points = points_in(&tx, &d.project)?;
            (d.rows_json, d.sha256) = build(&points);
            d.version = last_version_in(&tx, &d.project)? + 1;
            d.lock = None;
            tx.execute(
                "INSERT INTO drafts (id, project, version, rows_json, sha256, made_at, journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
                params![d.id, d.project, d.version, d.rows_json, d.sha256, d.made_at],
            )?;
            keep_in(&tx, &key, &answer(&d))?;
            tx.commit()?;
            Ok(Put::New(d))
        })
    }

    /// Lock the project's draft `version` (`journaled` 0: its event follows), only while it is
    /// the latest version and its hash is `sha256` (`DraftChanged` else); once (`DraftLocked`).
    pub fn lock_draft(
        &self,
        project: String,
        version: i64,
        sha256: String,
        lock: DraftLock,
        key: ReqKey,
        answer: fn(&DraftRow) -> String,
    ) -> Result<Put<DraftRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay_put(&tx, &key)? {
                return Ok(w);
            }
            let Some(mut d) = draft_in(&tx, &project, version)? else {
                return Ok(Put::Refused(TalkRefused::DraftMissing));
            };
            if d.lock.is_some() {
                return Ok(Put::Refused(TalkRefused::DraftLocked));
            }
            if last_version_in(&tx, &project)? != version || d.sha256 != sha256 {
                return Ok(Put::Refused(TalkRefused::DraftChanged));
            }
            tx.execute(
                "INSERT INTO draft_locks (id, project, version, sha256, who, at, journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
                params![d.id, d.project, d.version, d.sha256, lock.who, lock.at],
            )?;
            d.lock = Some(lock);
            keep_in(&tx, &key, &answer(&d))?;
            tx.commit()?;
            Ok(Put::New(d))
        })
    }

    /// Every version of the project's draft with its lock, oldest first.
    pub fn drafts(&self, project: &str) -> Result<Vec<DraftRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{DRAFT_SELECT} WHERE d.project = ?1 ORDER BY d.version"))?;
        let rows = st.query_map(params![project], draft_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// One version of the project's draft.
    pub fn draft(&self, project: &str, version: i64) -> Result<Option<DraftRow>> {
        let c = self.read()?;
        Ok(draft_in(&c, project, version)?)
    }

    /// A draft by its id (its event; a lock has the draft's id).
    pub fn draft_by_id(&self, id: &str) -> Result<Option<DraftRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{DRAFT_SELECT} WHERE d.id = ?1"),
            params![id],
            draft_from,
        )
        .optional()?)
    }

    /// One write of a point by its id ([`point_put_id`]).
    pub fn point_put(&self, id: &str) -> Result<Option<PointPutRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            "SELECT id, project, point, rev, at FROM point_puts WHERE id = ?1",
            params![id],
            |r| {
                Ok(PointPutRow {
                    id: r.get(0)?,
                    project: r.get(1)?,
                    point: r.get(2)?,
                    rev: r.get(3)?,
                    at: r.get(4)?,
                })
            },
        )
        .optional()?)
    }

    // ---- FLOW 5.1.1-5.1.3: the breakdown, its order and 先不做 (做法 r3; version V_SPLIT) ----

    /// Write a breakdown as the project's next version (1, 2, …) in one transaction with its
    /// items, their lines and marks, its 要先有 and the request (18992 r1 L2: all of it or none
    /// of it; one row, so one event). A project with a claim filed is `AlreadyStarted` (重拆 is
    /// closed); an item keyed as one of the latest version whose 怎麼試 the person confirmed
    /// keeps that 怎麼試 (`TestsLocked` with the key else) and its lock. The tree_rev moves on.
    pub fn submit_breakdown(
        &self,
        b: NewBreakdown,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&BreakdownRow) -> String + Send + 'static,
    ) -> Result<Wrote<BreakdownRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if project_in(&tx, &b.project)?.is_none() {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            }
            if started_in(&tx, &b.project)? {
                return refused(tx, &key, keep, FlowRefused::AlreadyStarted);
            }
            let latest = latest_split_in(&tx, &b.project)?;
            // 第 2 條: 怎麼試 the person confirmed is not the AI's to change
            let mut locks: Vec<(String, String)> = Vec::new();
            for it in &b.items {
                if let Some((text, sha)) = locked_by_key_in(&tx, &b.project, latest, &it.key)? {
                    if test_lines(&text) != test_lines(&it.how_to_test) {
                        let why = FlowRefused::TestsLocked(it.key.clone());
                        return refused(tx, &key, keep, why);
                    }
                    locks.push((it.id.clone(), sha));
                }
            }
            let row = BreakdownRow {
                id: b.id,
                project: b.project,
                version: latest.unwrap_or(0) + 1,
                draft_version: b.draft_version,
                tree_json: b.tree_json,
                rows_skipped_json: b.rows_skipped_json,
                who: b.who,
                at: b.at,
            };
            tx.execute(
                "INSERT INTO breakdowns (id, project, version, draft_version, tree_json,
                                         rows_skipped_json, who, at, journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
                params![
                    row.id,
                    row.project,
                    row.version,
                    row.draft_version,
                    row.tree_json,
                    row.rows_skipped_json,
                    row.who,
                    row.at
                ],
            )?;
            let version = row.version.to_string();
            let mut places: BTreeMap<Option<String>, i64> = BTreeMap::new();
            for it in &b.items {
                let ord = places.entry(it.parent.clone()).or_insert(0);
                *ord += 1;
                let text = test_lines(&it.how_to_test).join("\n");
                tx.execute(
                    &format!(
                        "INSERT INTO items ({ITEM_COLS})
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, NULL, NULL, NULL, 1)"
                    ),
                    params![
                        it.id,
                        row.project,
                        it.parent,
                        it.level,
                        *ord,
                        it.name,
                        text,
                        it.est_min
                    ],
                )?;
                let lines: Vec<TestEdit> = test_lines(&text)
                    .into_iter()
                    .map(|t| TestEdit {
                        n: None,
                        text: t.to_owned(),
                    })
                    .collect();
                if write_lines(&tx, &it.id, 1, &row.at, &lines)?.is_err() {
                    return Err(StoreError::Invalid("a breakdown item's lines were refused"));
                }
                let id = |kind: &str| format!("{}:{kind}", it.id);
                let from = id(MARK_FROM_BREAKDOWN);
                mark_in(&tx, &from, &it.id, MARK_FROM_BREAKDOWN, &version, &row.at)?;
                let keyed = id(MARK_SPLIT_KEY);
                mark_in(&tx, &keyed, &it.id, MARK_SPLIT_KEY, &it.key, &row.at)?;
                if it.too_big {
                    mark_in(&tx, &id(MARK_TOO_BIG), &it.id, MARK_TOO_BIG, "1", &row.at)?;
                }
            }
            for (item, sha) in &locks {
                let id = format!("{item}:{MARK_TESTS_LOCKED}");
                mark_in(&tx, &id, item, MARK_TESTS_LOCKED, sha, &row.at)?;
            }
            for (n, (item, needs)) in b.needs.iter().enumerate() {
                tx.execute(
                    "INSERT INTO item_prereqs (id, item, needs, breakdown_version, active, who, at)
                     VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6)",
                    params![
                        format!("{}:{n}", row.id),
                        item,
                        needs,
                        row.version,
                        row.who,
                        row.at
                    ],
                )?;
            }
            tree_moved_in(&tx, &row.project)?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// 先不做 (5.1.3) at the tree_rev read (else `TreeStale`): the item and all under it go
    /// aside; each item above whose every child is then aside goes too, as the flow's own
    /// ([`BY_FLOW`], [`WHY_ALL_TASKS`]); a broken-down tree keeps one major item (`LastMajor`,
    /// nothing written, aeb5c r1 L1). A row each with the parent and place it had, and the
    /// spans `d.close` ends, in one transaction (18992 r1 L3; a span no longer running:
    /// `StepMoved`, nothing written). The item's step and work stay as they are.
    pub fn defer_item(
        &self,
        d: DeferAct,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&[DeferRow]) -> String + Send + 'static,
    ) -> Result<Wrote<Vec<DeferRow>>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(item) = item_in(&tx, &d.item)? else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            let Some(project) = project_in(&tx, &item.project)? else {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            };
            if d.tree_rev != project.tree_rev {
                return refused(tx, &key, keep, FlowRefused::TreeStale(project.tree_rev));
            }
            let now = current_items_in(&tx, &item.project)?;
            if !now.iter().any(|i| i.id == item.id) {
                return refused(tx, &key, keep, FlowRefused::NotCurrent);
            }
            if aside_in(&tx, &item.id)? {
                return refused(tx, &key, keep, FlowRefused::AlreadyDeferred);
            }
            let mut aside: Vec<String> = Vec::new();
            for i in &now {
                if deferred_in(&tx, &i.id)?.is_some() {
                    aside.push(i.id.clone());
                }
            }
            let split = latest_split_in(&tx, &item.project)?.is_some();
            let Some(plan) = defer_plan(&now, &aside, &item.id, split) else {
                return refused(tx, &key, keep, FlowRefused::LastMajor);
            };
            if chain_in(&tx, &d.close, &[])? != SpanWrite::Done {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
            let mut rows: Vec<DeferRow> = Vec::new();
            for (n, id) in plan.iter().enumerate() {
                let Some(it) = now.iter().find(|i| &i.id == id) else {
                    continue;
                };
                let sibs = current_siblings_of(&now, it.parent.as_deref());
                let (row_id, who, reason) = if n == 0 {
                    (d.id.clone(), d.who.clone(), d.reason.clone())
                } else {
                    let why = Some(WHY_ALL_TASKS.to_owned());
                    (format!("{}.{n}", d.id), BY_FLOW.to_owned(), why)
                };
                let row = DeferRow {
                    id: row_id,
                    project: it.project.clone(),
                    item: id.clone(),
                    action: DEFER.to_owned(),
                    reason,
                    parent: it.parent.clone(),
                    position: place_of(&sibs, id),
                    who,
                    at: key.at.clone(),
                };
                insert_defer(&tx, &row)?;
                rows.push(row);
            }
            tree_moved_in(&tx, &item.project)?;
            keep_in(&tx, &key, &answer(&rows))?;
            tx.commit()?;
            Ok(Wrote::New(rows))
        })
    }

    /// 加回來 (5.1.3) at the tree_rev read: an item put aside itself comes back to the place it
    /// had. An item above it put aside by the flow's own 先不做 comes back with it, a row each
    /// (aeb5c r1 M3, reason [`WHY_WITH_TASK`]); one the person put aside is `ParentDeferred`
    /// (bring that one back first) and nothing is written.
    pub fn undefer_item(
        &self,
        d: UndeferAct,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&[DeferRow]) -> String + Send + 'static,
    ) -> Result<Wrote<Vec<DeferRow>>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(item) = item_in(&tx, &d.item)? else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            let Some(project) = project_in(&tx, &item.project)? else {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            };
            if d.tree_rev != project.tree_rev {
                return refused(tx, &key, keep, FlowRefused::TreeStale(project.tree_rev));
            }
            let now = current_items_in(&tx, &item.project)?;
            if !now.iter().any(|i| i.id == item.id) {
                return refused(tx, &key, keep, FlowRefused::NotCurrent);
            }
            let Some(first) = deferred_in(&tx, &item.id)? else {
                return refused(tx, &key, keep, FlowRefused::NotDeferred);
            };
            let mut back: Vec<DeferRow> = vec![first];
            let mut up = item.parent.clone();
            let mut steps = 0;
            while let Some(p) = up {
                steps += 1;
                if steps > SPLIT_LEVEL_MAX {
                    break;
                }
                if let Some(was) = deferred_in(&tx, &p)? {
                    // aeb5c r1 M3: the flow's own 先不做 comes back with the task, the person's not
                    if was.who != BY_FLOW {
                        return refused(tx, &key, keep, FlowRefused::ParentDeferred);
                    }
                    back.push(was);
                }
                up = now.iter().find(|i| i.id == p).and_then(|i| i.parent.clone());
            }
            let mut rows: Vec<DeferRow> = Vec::new();
            for (n, was) in back.iter().enumerate() {
                let (row_id, reason) = if n == 0 {
                    (d.id.clone(), None)
                } else {
                    (format!("{}.{n}", d.id), Some(WHY_WITH_TASK.to_owned()))
                };
                let row = DeferRow {
                    id: row_id,
                    project: was.project.clone(),
                    item: was.item.clone(),
                    action: UNDEFER.to_owned(),
                    reason,
                    parent: was.parent.clone(),
                    position: was.position,
                    who: d.who.clone(),
                    at: key.at.clone(),
                };
                insert_defer(&tx, &row)?;
                // 加回來回到原本的位置: the place it had among the items under the same parent
                let parent = now.iter().find(|i| i.id == was.item).and_then(|i| i.parent.clone());
                let sibs = current_siblings_of(&now, parent.as_deref());
                put_at_in(&tx, sibs, &was.item, was.position)?;
                rows.push(row);
            }
            tree_moved_in(&tx, &item.project)?;
            keep_in(&tx, &key, &answer(&rows))?;
            tx.commit()?;
            Ok(Wrote::New(rows))
        })
    }

    /// Name (`active`) or take off a 要先有 between two items of the tree now (`NotCurrent`
    /// else): never the item itself or one above or under it (`NeedsBad`), never a round
    /// (`NeedsCycle` with it). The row carries the latest breakdown version (0: none).
    pub fn set_prereq(
        &self,
        s: PrereqSet,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&PrereqRow) -> String + Send + 'static,
    ) -> Result<Wrote<PrereqRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(item) = item_in(&tx, &s.item)? else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            let now = current_items_in(&tx, &item.project)?;
            let here = |id: &str| now.iter().any(|i| i.id == id);
            if !here(&s.item) || !here(&s.needs) {
                return refused(tx, &key, keep, FlowRefused::NotCurrent);
            }
            let related = s.item == s.needs
                || is_under(&tx, &s.item, &s.needs)?
                || is_under(&tx, &s.needs, &s.item)?;
            if related {
                return refused(tx, &key, keep, FlowRefused::NeedsBad);
            }
            if s.active {
                let mut edges: Vec<(String, String)> = prereqs_now_in(&tx, &now)?
                    .into_iter()
                    .map(|p| (p.item, p.needs))
                    .collect();
                edges.push((s.item.clone(), s.needs.clone()));
                if let Some(round) = needs_cycle(&edges) {
                    return refused(tx, &key, keep, FlowRefused::NeedsCycle(round));
                }
            }
            let row = PrereqRow {
                id: s.id,
                item: s.item,
                needs: s.needs,
                breakdown_version: latest_split_in(&tx, &item.project)?.unwrap_or(0),
                active: s.active,
                who: s.who,
                at: key.at.clone(),
            };
            tx.execute(
                "INSERT INTO item_prereqs (id, item, needs, breakdown_version, active, who, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    row.id,
                    row.item,
                    row.needs,
                    row.breakdown_version,
                    i64::from(row.active),
                    row.who,
                    row.at
                ],
            )?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// 確認怎麼試 (5.1.1 第 2 條): the item's 怎麼試 is locked with the hash the owner's window
    /// bound, if it is still the one the window showed (`TestsChanged` else) and the item is of
    /// the tree now. A breakdown then keeps it ([`FlowDb::submit_breakdown`]).
    pub fn lock_tests(
        &self,
        l: TestsLock,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&MarkRow) -> String + Send + 'static,
    ) -> Result<Wrote<MarkRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(item) = item_in(&tx, &l.item)? else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            let now = current_items_in(&tx, &item.project)?;
            if !now.iter().any(|i| i.id == item.id) {
                return refused(tx, &key, keep, FlowRefused::NotCurrent);
            }
            if test_lines(&item.how_to_test) != test_lines(&l.how_to_test) {
                return refused(tx, &key, keep, FlowRefused::TestsChanged);
            }
            let row = MarkRow {
                item: item.id,
                kind: MARK_TESTS_LOCKED.to_owned(),
                value: l.sha256,
                at: key.at.clone(),
            };
            mark_in(&tx, &l.id, &row.item, &row.kind, &row.value, &row.at)?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// Name the project's breaker (拆解席; aibd checked it is a member of the talk's thread).
    pub fn set_breaker(
        &self,
        b: BreakerRow,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&BreakerRow) -> String + Send + 'static,
    ) -> Result<Wrote<BreakerRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if project_in(&tx, &b.project)?.is_none() {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            }
            tx.execute(
                "INSERT INTO project_breakers (id, project, breaker, set_by, at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![b.id, b.project, b.breaker, b.set_by, b.at],
            )?;
            keep_in(&tx, &key, &answer(&b))?;
            tx.commit()?;
            Ok(Wrote::New(b))
        })
    }

    /// The project's breaker row in force, if the page named one.
    pub fn breaker(&self, project: &str) -> Result<Option<BreakerRow>> {
        let c = self.read()?;
        Ok(breaker_in(&c, project)?)
    }

    /// One version of the project's breakdown (an older one stays readable after 重拆).
    pub fn breakdown(&self, project: &str, version: i64) -> Result<Option<BreakdownRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{BREAKDOWN_SELECT} WHERE project = ?1 AND version = ?2"),
            params![project, version],
            breakdown_from,
        )
        .optional()?)
    }

    /// A breakdown by its id (its event).
    pub fn breakdown_by_id(&self, id: &str) -> Result<Option<BreakdownRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{BREAKDOWN_SELECT} WHERE id = ?1"),
            params![id],
            breakdown_from,
        )
        .optional()?)
    }

    /// The items a breakdown version made (by level, parent and place), whatever the tree now.
    pub fn breakdown_items(&self, project: &str, version: i64) -> Result<Vec<ItemRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT {ITEM_COLS} FROM items WHERE project = ?1 AND EXISTS (
                 SELECT 1 FROM item_marks m WHERE m.item = items.id AND m.kind = ?3
                    AND m.value = ?2)
             ORDER BY level, parent, ord, rowid"
        ))?;
        let v = version.to_string();
        let rows = st.query_map(params![project, v, MARK_FROM_BREAKDOWN], item_from)?;
        let mut items = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        for it in &mut items {
            it.tests = lines_in(&c, &it.id)?;
        }
        Ok(items)
    }

    /// The tree now and what 5.1 keeps beside it ([`SplitView`]), read in one transaction;
    /// none for no such project.
    pub fn split_view(&self, project: &str) -> Result<Option<SplitView>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let Some(p) = project_in(&tx, project)? else {
            return Ok(None);
        };
        let items = current_items_in(&tx, project)?;
        let here = |id: &str| items.iter().any(|i| i.id == id);
        let versions: Vec<i64> = {
            let mut st =
                tx.prepare("SELECT version FROM breakdowns WHERE project = ?1 ORDER BY version")?;
            let rows = st.query_map(params![project], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let breakdown = match versions.last() {
            Some(v) => tx
                .query_row(
                    &format!("{BREAKDOWN_SELECT} WHERE project = ?1 AND version = ?2"),
                    params![project, v],
                    breakdown_from,
                )
                .optional()?,
            None => None,
        };
        let marks: Vec<MarkRow> = {
            let mut st = tx.prepare(
                "SELECT m.item, m.kind, m.value, m.at FROM item_marks m
                   JOIN items i ON i.id = m.item WHERE i.project = ?1 ORDER BY m.rowid",
            )?;
            let rows = st.query_map(params![project], |r| {
                Ok(MarkRow {
                    item: r.get(0)?,
                    kind: r.get(1)?,
                    value: r.get(2)?,
                    at: r.get(3)?,
                })
            })?;
            let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            all.into_iter().filter(|m| here(&m.item)).collect()
        };
        let defers: Vec<DeferRow> = {
            let mut st = tx.prepare(&format!("{DEFER_SELECT} WHERE project = ?1 ORDER BY rowid"))?;
            let rows = st.query_map(params![project], defer_from)?;
            let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            all.into_iter().filter(|d| here(&d.item)).collect()
        };
        let prereqs = prereqs_now_in(&tx, &items)?;
        let breaker = breaker_in(&tx, project)?;
        let started = started_in(&tx, project)?;
        Ok(Some(SplitView {
            project: p,
            breakdown,
            versions,
            items,
            marks,
            prereqs,
            defers,
            breaker,
            started,
        }))
    }

    // ---- FLOW 5.2.1, 5.2.2, 5.2.4: the summary and the team (做法 r3b; version V_SUMMARY) ----

    /// Start a round of the summary with the request, in one transaction. A round of the
    /// project still running (no summary yet) is `SummaryRunning` and nothing is written
    /// (18992 r1 L1: one at a time).
    pub fn start_summary(
        &self,
        r: SummaryRound,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&SummaryRound) -> String + Send + 'static,
    ) -> Result<Wrote<SummaryRound>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if project_in(&tx, &r.project)?.is_none() {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            }
            if running_in(&tx, &r.project)?.is_some() {
                return refused(tx, &key, keep, FlowRefused::SummaryRunning);
            }
            tx.execute(
                "INSERT INTO summary_rounds (id, project, breakdown_version, tree_rev, brands_json,
                                             chars, input_text, aib_json, due_unix, who, at,
                                             journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0)",
                params![
                    r.id,
                    r.project,
                    r.breakdown_version,
                    r.tree_rev,
                    r.brands_json,
                    r.chars,
                    r.input_text,
                    r.aib_json,
                    r.due_unix,
                    r.who,
                    r.at
                ],
            )?;
            keep_in(&tx, &key, &answer(&r))?;
            tx.commit()?;
            Ok(Wrote::New(r))
        })
    }

    /// A brand's row in a round, aibd's own (R33; no request key): the `reading` row only as
    /// the brand's first, an ending row only while the brand has none and the round has no
    /// summary. `false`: nothing written.
    pub fn hear_summary(&self, f: FindingRow) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if round_in(&tx, &f.summary)?.is_none() {
                return Ok(false);
            }
            let done: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM summaries WHERE round = ?1)",
                params![f.summary],
                |r| r.get(0),
            )?;
            let had: Vec<String> = {
                let mut st = tx.prepare(
                    "SELECT ended FROM summary_findings WHERE summary = ?1 AND brand = ?2",
                )?;
                let rows = st.query_map(params![f.summary, f.brand], |r| r.get(0))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let ended = had.iter().any(|e| e != ENDED_READING);
            let first = f.ended == ENDED_READING && !had.is_empty();
            if done || ended || first {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO summary_findings (id, summary, brand, seat, model, ended,
                                               finding_json, at, journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
                params![
                    f.id,
                    f.summary,
                    f.brand,
                    f.seat,
                    f.model,
                    f.ended,
                    f.finding_json,
                    f.at
                ],
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// The round's summary, once (none: the round is gone or has one already): the round's
    /// breakdown version and tree_rev, and the project's tree_rev now as `tree_rev_end`, read
    /// in this transaction (aeb5c r3b N1).
    pub fn finish_summary(&self, s: NewSummary) -> Result<Option<SummaryRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            let Some(r) = round_in(&tx, &s.round)? else {
                return Ok(None);
            };
            let done: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM summaries WHERE round = ?1)",
                params![s.round],
                |r| r.get(0),
            )?;
            let Some(p) = project_in(&tx, &r.project)? else {
                return Ok(None);
            };
            if done {
                return Ok(None);
            }
            let row = SummaryRow {
                id: s.id,
                round: r.id,
                project: r.project,
                breakdown_version: r.breakdown_version,
                tree_rev: r.tree_rev,
                tree_rev_end: p.tree_rev,
                rows_json: s.rows_json,
                headline: s.headline,
                at: s.at,
            };
            tx.execute(
                "INSERT INTO summaries (id, round, project, breakdown_version, tree_rev,
                                        tree_rev_end, rows_json, headline, at, journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0)",
                params![
                    row.id,
                    row.round,
                    row.project,
                    row.breakdown_version,
                    row.tree_rev,
                    row.tree_rev_end,
                    row.rows_json,
                    row.headline,
                    row.at
                ],
            )?;
            tx.commit()?;
            Ok(Some(row))
        })
    }

    /// 「還是照這樣開始」 on a summary (`SummaryMissing` else), with the request.
    pub fn summary_go(
        &self,
        g: GoRow,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&GoRow) -> String + Send + 'static,
    ) -> Result<Wrote<GoRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let there: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM summaries WHERE id = ?1)",
                params![g.summary],
                |r| r.get(0),
            )?;
            if !there {
                return refused(tx, &key, keep, FlowRefused::SummaryMissing);
            }
            tx.execute(
                "INSERT INTO summary_goes (id, summary, seen, who, at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![g.id, g.summary, g.seen, g.who, g.at],
            )?;
            keep_in(&tx, &key, &answer(&g))?;
            tx.commit()?;
            Ok(Wrote::New(g))
        })
    }

    /// One round.
    pub fn summary_round(&self, id: &str) -> Result<Option<SummaryRound>> {
        let c = self.read()?;
        Ok(round_in(&c, id)?)
    }

    /// Every round still running, of every project (aibd's start arms their time again).
    pub fn running_rounds(&self) -> Result<Vec<SummaryRound>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{ROUND_SELECT} WHERE NOT EXISTS (SELECT 1 FROM summaries s
                 WHERE s.round = summary_rounds.id) ORDER BY rowid"
        ))?;
        let rows = st.query_map([], round_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// A round's brand rows, in the order written.
    pub fn summary_findings(&self, round: &str) -> Result<Vec<FindingRow>> {
        let c = self.read()?;
        Ok(findings_in(&c, round)?)
    }

    /// A brand row by its id (its event).
    pub fn finding_by_id(&self, id: &str) -> Result<Option<FindingRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{FINDING_SELECT} WHERE id = ?1"),
            params![id],
            finding_from,
        )
        .optional()?)
    }

    /// A summary by its id.
    pub fn summary_by_id(&self, id: &str) -> Result<Option<SummaryRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{SUMMARY_SELECT} WHERE id = ?1"),
            params![id],
            summary_from,
        )
        .optional()?)
    }

    /// The summary of a round, if it has one.
    pub fn summary_of_round(&self, round: &str) -> Result<Option<SummaryRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{SUMMARY_SELECT} WHERE round = ?1"),
            params![round],
            summary_from,
        )
        .optional()?)
    }

    /// The project's rounds, their rows, its summaries and their 照這樣開始 ([`SummaryView`]),
    /// read in one transaction; none for no such project.
    pub fn summary_view(&self, project: &str) -> Result<Option<SummaryView>> {
        let mut c = self.read()?;
        let tx = c.transaction()?;
        let Some(p) = project_in(&tx, project)? else {
            return Ok(None);
        };
        let rounds: Vec<SummaryRound> = {
            let mut st = tx.prepare(&format!(
                "{ROUND_SELECT} WHERE project = ?1
                 ORDER BY rowid"
            ))?;
            let rows = st.query_map(params![project], round_from)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut findings: Vec<FindingRow> = Vec::new();
        for r in &rounds {
            findings.extend(findings_in(&tx, &r.id)?);
        }
        let summaries: Vec<SummaryRow> = {
            let mut st = tx.prepare(&format!(
                "{SUMMARY_SELECT} WHERE project = ?1
                 ORDER BY rowid"
            ))?;
            let rows = st.query_map(params![project], summary_from)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let goes: Vec<GoRow> = {
            let mut st = tx.prepare(&format!(
                "{GO_SELECT} WHERE summary IN (SELECT id FROM summaries WHERE project = ?1)
                 ORDER BY rowid"
            ))?;
            let rows = st.query_map(params![project], go_from)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        Ok(Some(SummaryView {
            project: p,
            rounds,
            findings,
            summaries,
            goes,
        }))
    }

    /// Write the project's team as its next version (1, 2, …) with the request.
    pub fn plan_team(
        &self,
        p: NewTeamPlan,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&TeamPlanRow) -> String + Send + 'static,
    ) -> Result<Wrote<TeamPlanRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if project_in(&tx, &p.project)?.is_none() {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            }
            let last: Option<i64> = tx.query_row(
                "SELECT MAX(version) FROM team_plans WHERE project = ?1",
                params![p.project],
                |r| r.get(0),
            )?;
            let row = TeamPlanRow {
                id: p.id,
                project: p.project,
                version: last.unwrap_or(0) + 1,
                breakdown_version: p.breakdown_version,
                plan_json: p.plan_json,
                from_ai: p.from_ai,
                who: p.who,
                at: p.at,
            };
            tx.execute(
                "INSERT INTO team_plans (id, project, version, breakdown_version, plan_json,
                                         from_ai, who, at, journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
                params![
                    row.id,
                    row.project,
                    row.version,
                    row.breakdown_version,
                    row.plan_json,
                    i64::from(row.from_ai),
                    row.who,
                    row.at
                ],
            )?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// Every version of the project's team, in order.
    pub fn team_plans(&self, project: &str) -> Result<Vec<TeamPlanRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{PLAN_SELECT} WHERE project = ?1
             ORDER BY version"
        ))?;
        let rows = st.query_map(params![project], plan_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// A team version by its id (its event).
    pub fn team_plan_by_id(&self, id: &str) -> Result<Option<TeamPlanRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{PLAN_SELECT} WHERE id = ?1"),
            params![id],
            plan_from,
        )
        .optional()?)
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
            | FlowRefused::AlreadyStarted
            | FlowRefused::MoveAcrossParents
            | FlowRefused::AlreadyDeferred
            | FlowRefused::NotDeferred
            | FlowRefused::ParentDeferred
            | FlowRefused::LastMajor
            | FlowRefused::ItemDeferred
            | FlowRefused::NotCurrent
            | FlowRefused::TestsLocked(_)
            | FlowRefused::TestsChanged
            | FlowRefused::NeedsBad
            | FlowRefused::NeedsCycle(_)
            | FlowRefused::SummaryRunning
            | FlowRefused::SummaryMissing => None,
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
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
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
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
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

    /// What a file below [`V_DRAFTS`] does not have (FLOW 4.1, and FLOW 5.1's [`V_SPLIT`] and
    /// FLOW 5.2's [`V_SUMMARY`] tables after it); every older-file test takes it away with the
    /// older versions' tables.
    const DROP_DRAFTS: &str = "
        DROP TRIGGER project_threads_no_update; DROP TRIGGER project_threads_no_delete;
        DROP TRIGGER project_threads_no_reuse; DROP TABLE project_threads;
        DROP TRIGGER points_no_update; DROP TRIGGER points_no_delete;
        DROP TRIGGER points_no_reuse; DROP TABLE points;
        DROP TRIGGER drafts_no_update; DROP TRIGGER drafts_no_delete;
        DROP TRIGGER drafts_no_reuse; DROP TABLE drafts;
        DROP TRIGGER draft_locks_no_update; DROP TRIGGER draft_locks_no_delete;
        DROP TRIGGER draft_locks_no_reuse; DROP TABLE draft_locks;
        DROP TRIGGER point_puts_no_update; DROP TRIGGER point_puts_no_delete;
        DROP TRIGGER point_puts_no_reuse; DROP TABLE point_puts;
        DROP TRIGGER breakdowns_no_update; DROP TRIGGER breakdowns_no_delete;
        DROP TRIGGER breakdowns_no_reuse; DROP TABLE breakdowns;
        DROP TRIGGER item_marks_no_update; DROP TRIGGER item_marks_no_delete;
        DROP TRIGGER item_marks_no_reuse; DROP TABLE item_marks;
        DROP TRIGGER item_prereqs_no_update; DROP TRIGGER item_prereqs_no_delete;
        DROP TRIGGER item_prereqs_no_reuse; DROP TABLE item_prereqs;
        DROP TRIGGER defers_no_update; DROP TRIGGER defers_no_delete;
        DROP TRIGGER defers_no_reuse; DROP TABLE defers;
        DROP TRIGGER project_breakers_no_update; DROP TRIGGER project_breakers_no_delete;
        DROP TRIGGER project_breakers_no_reuse; DROP TABLE project_breakers;
        DROP TRIGGER summary_rounds_no_update; DROP TRIGGER summary_rounds_no_delete;
        DROP TRIGGER summary_rounds_no_reuse; DROP TABLE summary_rounds;
        DROP TRIGGER summary_findings_no_update; DROP TRIGGER summary_findings_no_delete;
        DROP TRIGGER summary_findings_no_reuse; DROP TABLE summary_findings;
        DROP TRIGGER summaries_no_update; DROP TRIGGER summaries_no_delete;
        DROP TRIGGER summaries_no_reuse; DROP TABLE summaries;
        DROP TRIGGER summary_goes_no_update; DROP TRIGGER summary_goes_no_delete;
        DROP TRIGGER summary_goes_no_reuse; DROP TABLE summary_goes;
        DROP TRIGGER team_plans_no_update; DROP TRIGGER team_plans_no_delete;
        DROP TRIGGER team_plans_no_reuse; DROP TABLE team_plans;";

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
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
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
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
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
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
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

    // ---- FLOW 4.1: the talk, its points and the draft (version V_DRAFTS) ----

    // DS1 (4.1 §4, 18992 r1 N1) a version 6 file opens at V_DRAFTS with the four tables and
    // their triggers, its rows kept: no version 7 to 9 is needed on the way
    #[test]
    fn a_version_6_file_comes_to_the_drafts_version_with_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
        c.pragma_update(None, "user_version", 6).expect("back to 6");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert!(FLOW_SCHEMA >= V_DRAFTS);
        assert_eq!(table_cols(&c, "project_threads"), TALK_COLS);
        assert_eq!(table_cols(&c, "points"), POINT_COLS);
        assert_eq!(table_cols(&c, "drafts"), DRAFT_COLS);
        assert_eq!(table_cols(&c, "draft_locks"), LOCK_COLS);
        for t in ["project_threads", "points", "drafts", "draft_locks"] {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(reuse.contains("append_only"), "reason: no_reuse_trigger {t}");
        }
        assert_eq!(db.projects().expect("list").len(), 1, "reason: rows_lost");
        assert!(db.talk("p1").expect("talk").is_none());
    }

    fn talk_row(id: &str, collector: &str) -> TalkRow {
        TalkRow {
            id: id.into(),
            project: "p1".into(),
            thread_id: "t_00112233aabbccdd".into(),
            collector: collector.into(),
            set_by: "page:1".into(),
            at: "t".into(),
        }
    }

    fn talk_done(t: &TalkRow) -> String {
        t.id.clone()
    }

    fn draft_built(points: &[PointRow]) -> (String, String) {
        let ids: Vec<&str> = points.iter().map(|p| p.id.as_str()).collect();
        (ids.join(","), format!("sha-{}", ids.len()))
    }

    fn draft_done(d: &DraftRow) -> String {
        d.id.clone()
    }

    // DS2 (4.1 §2, §3, R14) points, talks, drafts and locks are only added; a draft is locked once
    #[test]
    fn talk_points_and_drafts_are_only_added_and_a_draft_locks_once() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("kp", "hp"))
            .expect("project");
        let w = db.open_talk(talk_row("pt1", "seat:a"), key("t1", "t1"), talk_done);
        assert!(matches!(w.expect("talk"), Put::New(_)));
        let again = db.open_talk(talk_row("pt2", "seat:b"), key("t2", "t2"), talk_done);
        match again.expect("again") {
            Put::Refused(TalkRefused::TalkThere(t)) => assert_eq!(t.id, "pt1"),
            other => panic!("reason: second_talk {other:?}"),
        }
        let made = db.make_draft(
            DraftRow {
                id: "dd1".into(),
                project: "p1".into(),
                version: 0,
                rows_json: String::new(),
                sha256: String::new(),
                made_at: "t".into(),
                lock: None,
            },
            key("d1", "d1"),
            draft_built,
            draft_done,
        );
        let made = match made.expect("make") {
            Put::New(d) => d,
            other => panic!("reason: not_made {other:?}"),
        };
        assert_eq!((made.version, made.sha256.as_str()), (1, "sha-0"));
        let lock = DraftLock {
            who: "person".into(),
            at: "t".into(),
        };
        let first = db.lock_draft(
            "p1".into(),
            1,
            "sha-0".into(),
            lock.clone(),
            key("l1", "l1"),
            draft_done,
        );
        assert!(matches!(first.expect("lock"), Put::New(_)));
        let second = db.lock_draft(
            "p1".into(),
            1,
            "sha-0".into(),
            lock,
            key("l2", "l2"),
            draft_done,
        );
        assert_eq!(second.expect("again"), Put::Refused(TalkRefused::DraftLocked));
        drop(db);
        let c = raw(&p);
        c.execute(
            "INSERT INTO points (id, rev, project, text, state, source, post_id, quote, who, at)
             VALUES ('pp1', 1, 'p1', 'x', 'open', 'ai_suggest', NULL, NULL, 'seat:a', 't')",
            [],
        )
        .expect("point");
        assert!(refused(c.execute("UPDATE points SET text = 'y'", [])));
        assert!(refused(c.execute("DELETE FROM points", [])));
        assert!(refused(c.execute(
            "INSERT OR REPLACE INTO points (id, rev, project, text, state, source, post_id,
                                            quote, who, at)
             VALUES ('pp1', 1, 'p1', 'z', 'open', 'ai_suggest', NULL, NULL, 'seat:a', 't')",
            []
        )));
        assert!(refused(c.execute("UPDATE project_threads SET collector = 'b'", [])));
        assert!(refused(c.execute("UPDATE drafts SET rows_json = 'x'", [])));
        assert!(refused(c.execute("DELETE FROM draft_locks", [])));
        assert!(refused(c.execute(
            "INSERT INTO draft_locks (id, project, version, sha256, who, at, journaled)
             VALUES ('dd1', 'p1', 1, 'sha-0', 'person', 't2', 0)",
            []
        )));
    }

    // ---- FLOW 5.1.1-5.1.3: the breakdown, its order and 先不做 (version V_SPLIT) ----

    /// What a file below [`V_SPLIT`] does not have (FLOW 5.1, and FLOW 5.2's [`V_SUMMARY`]
    /// tables after it); `DROP_DRAFTS` takes it too.
    const DROP_SPLIT: &str = "
        DROP TRIGGER breakdowns_no_update; DROP TRIGGER breakdowns_no_delete;
        DROP TRIGGER breakdowns_no_reuse; DROP TABLE breakdowns;
        DROP TRIGGER item_marks_no_update; DROP TRIGGER item_marks_no_delete;
        DROP TRIGGER item_marks_no_reuse; DROP TABLE item_marks;
        DROP TRIGGER item_prereqs_no_update; DROP TRIGGER item_prereqs_no_delete;
        DROP TRIGGER item_prereqs_no_reuse; DROP TABLE item_prereqs;
        DROP TRIGGER defers_no_update; DROP TRIGGER defers_no_delete;
        DROP TRIGGER defers_no_reuse; DROP TABLE defers;
        DROP TRIGGER project_breakers_no_update; DROP TRIGGER project_breakers_no_delete;
        DROP TRIGGER project_breakers_no_reuse; DROP TABLE project_breakers;
        DROP TRIGGER summary_rounds_no_update; DROP TRIGGER summary_rounds_no_delete;
        DROP TRIGGER summary_rounds_no_reuse; DROP TABLE summary_rounds;
        DROP TRIGGER summary_findings_no_update; DROP TRIGGER summary_findings_no_delete;
        DROP TRIGGER summary_findings_no_reuse; DROP TABLE summary_findings;
        DROP TRIGGER summaries_no_update; DROP TRIGGER summaries_no_delete;
        DROP TRIGGER summaries_no_reuse; DROP TABLE summaries;
        DROP TRIGGER summary_goes_no_update; DROP TRIGGER summary_goes_no_delete;
        DROP TRIGGER summary_goes_no_reuse; DROP TABLE summary_goes;
        DROP TRIGGER team_plans_no_update; DROP TRIGGER team_plans_no_delete;
        DROP TRIGGER team_plans_no_reuse; DROP TABLE team_plans;";

    // DSS1 (5.1 §4, 18992 r1 §4) a version 10 file (4.1's) opens at V_SPLIT with the five
    // tables and their triggers, its rows kept: 11 and 12 are not needed on the way
    #[test]
    fn a_version_10_file_comes_to_the_split_version_with_every_table() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.pragma_update(None, "user_version", V_DRAFTS)
            .expect("back to 10");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert!(FLOW_SCHEMA >= V_SPLIT);
        assert_eq!(table_cols(&c, "breakdowns"), BREAKDOWN_COLS);
        assert_eq!(table_cols(&c, "item_marks"), ITEM_MARK_COLS);
        assert_eq!(table_cols(&c, "item_prereqs"), PREREQ_COLS);
        assert_eq!(table_cols(&c, "defers"), DEFER_COLS);
        assert_eq!(table_cols(&c, "project_breakers"), BREAKER_COLS);
        for t in [
            "breakdowns",
            "item_marks",
            "item_prereqs",
            "defers",
            "project_breakers",
        ] {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(reuse.contains("append_only"), "reason: no_reuse_trigger {t}");
        }
        assert_eq!(db.projects().expect("list").len(), 1, "reason: rows_lost");
        let view = db.split_view("p1").expect("view").expect("project");
        assert!(view.breakdown.is_none() && view.items.is_empty());
    }

    fn split_item(id: &str, key: &str, parent: Option<String>, level: i64) -> SplitItem {
        SplitItem {
            id: id.into(),
            key: key.into(),
            parent,
            level,
            name: format!("name {key}"),
            how_to_test: format!("{key} opens"),
            est_min: Some(30),
            too_big: false,
        }
    }

    /// The four layers, one item each, ids `<v>o`, `<v>m`, `<v>s`, `<v>t`.
    fn four(v: &str) -> Vec<SplitItem> {
        let id = |k: &str| format!("{v}{k}");
        vec![
            split_item(&id("o"), "o", None, LEVEL_OUTLINE),
            split_item(&id("m"), "m", Some(id("o")), LEVEL_MAJOR),
            split_item(&id("s"), "s", Some(id("m")), LEVEL_MINOR),
            split_item(&id("t"), "t", Some(id("s")), LEVEL_TASK),
        ]
    }

    fn breakdown(id: &str, items: Vec<SplitItem>) -> NewBreakdown {
        NewBreakdown {
            id: id.into(),
            project: "p1".into(),
            draft_version: 1,
            tree_json: "[]".into(),
            rows_skipped_json: "[]".into(),
            who: "seat:a".into(),
            at: "t".into(),
            items,
            needs: Vec::new(),
        }
    }

    fn bd_done(b: &BreakdownRow) -> String {
        b.id.clone()
    }

    fn tree_ids(db: &FlowDb) -> Vec<String> {
        let t = db.tree("p1").expect("tree").expect("project");
        t.items.into_iter().map(|i| i.id).collect()
    }

    fn claim_on(db: &FlowDb, id: &str, item: &str) -> Wrote<TicketRow> {
        let t = NewTicket {
            id: id.into(),
            item: item.into(),
            kind: TicketKind::Claim,
            body: format!("{id} body"),
            at: "t".into(),
        };
        db.file_ticket(t, Filer::Person, key(id, id), keep, |r| r.id.clone())
            .expect("file")
    }

    // DSS2 (5.1.1; 18992 r1 L1, L2) a breakdown is written whole as the next version; the tree
    // now is the latest version only and an older one still reads; a claim on an older
    // version's item is refused; once a claim is filed no 重拆 is taken and nothing of it written
    #[test]
    fn a_breakdown_is_written_whole_and_the_tree_now_is_its_latest_version() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("kp", "hp"))
            .expect("project");
        let w = db
            .submit_breakdown(breakdown("b1", four("a")), key("s1", "s1"), keep, bd_done)
            .expect("submit");
        let b1 = match w {
            Wrote::New(b) => b,
            other => panic!("reason: not_written {other:?}"),
        };
        assert_eq!(b1.version, 1);
        assert_eq!(tree_ids(&db), ["ao", "am", "as", "at"]);
        let w2 = db
            .submit_breakdown(breakdown("b2", four("b")), key("s2", "s2"), keep, bd_done)
            .expect("again");
        assert!(matches!(w2, Wrote::New(ref b) if b.version == 2));
        assert_eq!(
            tree_ids(&db),
            ["bo", "bm", "bs", "bt"],
            "reason: two_versions_in_the_tree"
        );
        assert_eq!(db.breakdown_items("p1", 1).expect("v1").len(), 4);
        assert!(db.breakdown("p1", 1).expect("read").is_some());
        assert_eq!(
            claim_on(&db, "c0", "at"),
            Wrote::Refused(FlowRefused::NotCurrent),
            "reason: claim_on_an_older_version"
        );
        assert!(matches!(claim_on(&db, "c1", "bt"), Wrote::New(_)));
        let w3 = db
            .submit_breakdown(breakdown("b3", four("c")), key("s3", "s3"), keep, bd_done)
            .expect("third");
        assert_eq!(w3, Wrote::Refused(FlowRefused::AlreadyStarted));
        assert!(db.breakdown("p1", 3).expect("read").is_none());
        assert!(db.item("co").expect("read").is_none(), "reason: half_written");
        let c = raw(&p);
        let events: i64 = c
            .query_row("SELECT COUNT(*) FROM breakdowns WHERE journaled = 0", [], |r| {
                r.get(0)
            })
            .expect("count");
        assert_eq!(events, 2, "reason: one_row_a_breakdown");
    }

    // DSS3 (5.1 §4, R14) the five tables are only added to
    #[test]
    fn the_split_tables_are_only_added_to() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let _db = open_at(&p);
        let c = raw(&p);
        c.execute(
            "INSERT INTO defers (id, project, item, action, reason, parent, position, who, at)
             VALUES ('d1', 'p1', 'i1', 'defer', NULL, NULL, 1, 'person', 't')",
            [],
        )
        .expect("defer");
        assert!(refused(c.execute(
            "UPDATE defers SET action = 'undefer' WHERE id = 'd1'",
            []
        )));
        assert!(refused(c.execute("DELETE FROM defers WHERE id = 'd1'", [])));
        assert!(refused(c.execute(
            "INSERT OR REPLACE INTO defers (id, project, item, action, reason, parent, position,
                                            who, at)
             VALUES ('d1', 'p1', 'i1', 'undefer', NULL, NULL, 1, 'person', 't')",
            []
        )));
        c.execute(
            "INSERT INTO item_marks (id, item, kind, value, at)
             VALUES ('m1', 'i1', 'how_to_test_locked', 'h', 't')",
            [],
        )
        .expect("mark");
        assert!(refused(c.execute("DELETE FROM item_marks WHERE id = 'm1'", [])));
        assert!(refused(c.execute(
            "UPDATE item_marks SET value = 'x' WHERE id = 'm1'",
            []
        )));
    }

    // ---- FLOW 5.2: the summary and the team (version V_SUMMARY) ----

    /// What a file below [`V_SUMMARY`] does not have (FLOW 5.2).
    const DROP_SUMMARY: &str = "
        DROP TRIGGER summary_rounds_no_update; DROP TRIGGER summary_rounds_no_delete;
        DROP TRIGGER summary_rounds_no_reuse; DROP TABLE summary_rounds;
        DROP TRIGGER summary_findings_no_update; DROP TRIGGER summary_findings_no_delete;
        DROP TRIGGER summary_findings_no_reuse; DROP TABLE summary_findings;
        DROP TRIGGER summaries_no_update; DROP TRIGGER summaries_no_delete;
        DROP TRIGGER summaries_no_reuse; DROP TABLE summaries;
        DROP TRIGGER summary_goes_no_update; DROP TRIGGER summary_goes_no_delete;
        DROP TRIGGER summary_goes_no_reuse; DROP TABLE summary_goes;
        DROP TRIGGER team_plans_no_update; DROP TRIGGER team_plans_no_delete;
        DROP TRIGGER team_plans_no_reuse; DROP TABLE team_plans;";

    const SUMMARY_TABLES: [&str; 5] = [
        "summary_rounds",
        "summary_findings",
        "summaries",
        "summary_goes",
        "team_plans",
    ];

    // DSM-S1 (5.2 §4) a version 13 file (5.1's) opens at V_SUMMARY with the five tables and
    // their triggers, its rows kept
    #[test]
    fn a_version_13_file_comes_to_the_summary_version_with_every_table() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.pragma_update(None, "user_version", V_SPLIT)
            .expect("back to 13");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, V_SUMMARY, "reason: not_upgraded");
        assert_eq!(FLOW_SCHEMA, V_SUMMARY);
        assert_eq!(table_cols(&c, "summary_rounds"), ROUND_COLS);
        assert_eq!(table_cols(&c, "summary_findings"), FINDING_COLS);
        assert_eq!(table_cols(&c, "summaries"), SUMMARY_COLS);
        assert_eq!(table_cols(&c, "summary_goes"), GO_COLS);
        assert_eq!(table_cols(&c, "team_plans"), PLAN_COLS);
        for t in SUMMARY_TABLES {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(reuse.contains("append_only"), "reason: no_reuse_trigger {t}");
        }
        assert_eq!(db.projects().expect("list").len(), 1, "reason: rows_lost");
        let view = db.summary_view("p1").expect("view").expect("project");
        assert!(view.rounds.is_empty() && view.summaries.is_empty());
    }

    fn round(id: &str, tree_rev: i64) -> SummaryRound {
        SummaryRound {
            id: id.into(),
            project: "p1".into(),
            breakdown_version: 1,
            tree_rev,
            brands_json: r#"["claude","grok"]"#.into(),
            chars: 10,
            input_text: "words".into(),
            aib_json: "[]".into(),
            due_unix: 1_797_000_000,
            who: "page:1".into(),
            at: "t".into(),
        }
    }

    fn row(id: &str, round: &str, brand: &str, ended: &str) -> FindingRow {
        FindingRow {
            id: id.into(),
            summary: round.into(),
            brand: brand.into(),
            seat: Some("seat_a1".into()),
            model: None,
            ended: ended.into(),
            finding_json: "{}".into(),
            at: "t".into(),
        }
    }

    fn round_done(r: &SummaryRound) -> String {
        r.id.clone()
    }

    fn finished(id: &str, round: &str) -> NewSummary {
        NewSummary {
            id: id.into(),
            round: round.into(),
            rows_json: "[]".into(),
            headline: HEADLINE_OK.into(),
            at: "t".into(),
        }
    }

    // DSM-S2 (5.2.1; 18992 r1 L1, aeb5c r3b N1) one round at a time: a second is refused while
    // the first has no summary; a brand's reading row once, then one ending row; the summary
    // once, with the tree_rev at its end; then the next round starts
    #[test]
    fn one_round_runs_at_a_time_and_ends_with_one_summary() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("kp", "hp"))
            .expect("project");
        let rev = db.project("p1").expect("read").expect("p1").tree_rev;
        let w = db
            .start_summary(round("u1", rev), key("r1", "r1"), keep, round_done)
            .expect("start");
        assert!(matches!(w, Wrote::New(_)), "reason: not_started");
        let again = db
            .start_summary(round("u2", rev), key("r2", "r2"), keep, round_done)
            .expect("again");
        assert_eq!(again, Wrote::Refused(FlowRefused::SummaryRunning));
        let hear = |f: FindingRow| db.hear_summary(f).expect("hear");
        assert!(hear(row("h1", "u1", "claude", ENDED_READING)));
        assert!(!hear(row("h2", "u1", "claude", ENDED_READING)), "reason: read_twice");
        assert!(hear(row("h3", "u1", "claude", ENDED_REPLIED)));
        assert!(!hear(row("h4", "u1", "claude", ENDED_TIMEOUT)), "reason: ended_twice");
        assert!(hear(row("h5", "u1", "grok", ENDED_NOT_OPENED)));
        assert_eq!(db.summary_findings("u1").expect("rows").len(), 3);
        // the order changes while the round runs: the summary keeps both tree_revs
        db.submit_breakdown(breakdown("b1", four("a")), key("s1", "s1"), keep, bd_done)
            .expect("submit");
        let s = db.finish_summary(finished("z1", "u1")).expect("finish");
        let s = s.expect("reason: no_summary");
        assert_eq!(s.tree_rev, rev);
        assert!(s.tree_rev_end > rev, "reason: end_rev_not_read");
        assert!(db.finish_summary(finished("z2", "u1")).expect("again").is_none());
        assert!(!hear(row("h6", "u1", "grok", ENDED_REPLIED)), "reason: after_summary");
        assert!(db.running_rounds().expect("running").is_empty());
        let next = db
            .start_summary(round("u3", rev), key("r3", "r3"), keep, round_done)
            .expect("next");
        assert!(matches!(next, Wrote::New(_)), "reason: next_round_refused");
        assert_eq!(db.running_rounds().expect("running").len(), 1);
        let go = GoRow {
            id: "g1".into(),
            summary: "z9".into(),
            seen: 1,
            who: "page:1".into(),
            at: "t".into(),
        };
        let got = db
            .summary_go(go, key("g1", "g1"), keep, |g| g.id.clone())
            .expect("go");
        assert_eq!(got, Wrote::Refused(FlowRefused::SummaryMissing));
        let view = db.summary_view("p1").expect("view").expect("project");
        assert_eq!((view.rounds.len(), view.summaries.len()), (2, 1));
    }

    fn plan(id: &str, from_ai: bool) -> NewTeamPlan {
        NewTeamPlan {
            id: id.into(),
            project: "p1".into(),
            breakdown_version: 1,
            plan_json: format!("{{\"id\":\"{id}\"}}"),
            from_ai,
            who: "seat:a".into(),
            at: "t".into(),
        }
    }

    // DSM-S3 (5.2.4, R14) a team is versions, each a new row; the five tables are only added to
    #[test]
    fn a_team_is_versions_and_the_summary_tables_are_only_added_to() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("kp", "hp"))
            .expect("project");
        let done = |t: &TeamPlanRow| t.id.clone();
        for (id, ai) in [("e1", true), ("e2", false)] {
            let w = db
                .plan_team(plan(id, ai), key(id, id), keep, done)
                .expect("plan");
            assert!(matches!(w, Wrote::New(_)), "reason: not_planned {id}");
        }
        let plans = db.team_plans("p1").expect("plans");
        let versions: Vec<(i64, bool)> = plans.iter().map(|t| (t.version, t.from_ai)).collect();
        assert_eq!(versions, [(1, true), (2, false)]);
        let c = raw(&p);
        assert!(refused(c.execute("UPDATE team_plans SET plan_json = 'x'", [])));
        assert!(refused(c.execute("DELETE FROM team_plans", [])));
        c.execute(
            "INSERT INTO summary_goes (id, summary, seen, who, at)
             VALUES ('g1', 'z1', 2, 'page:1', 't')",
            [],
        )
        .expect("go");
        assert!(refused(c.execute("UPDATE summary_goes SET seen = 0", [])));
        assert!(refused(c.execute("DELETE FROM summary_goes", [])));
        assert!(refused(c.execute(
            "INSERT OR REPLACE INTO summary_goes (id, summary, seen, who, at)
             VALUES ('g1', 'z1', 0, 'page:1', 't')",
            []
        )));
    }
}
