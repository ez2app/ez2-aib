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
//! **Version 7** (FLOW 2.1 做法 r2; 18992 r1 L1-L4 N1, aeb5c r2 L1-L2): the rulebooks
//! (流程規章). `rulebooks` names one (2.1: only the built-in 一般開發, [`RULEBOOK_GENERAL`]);
//! `rulebook_versions` keeps every version of its cells whole, as JSON, under the primary key
//! (rulebook, version): a change, a 還原預設 and a 取消還原 are each a new version, read and
//! numbered in one IMMEDIATE transaction ([`FlowDb::add_version`]), so two pages sending the
//! same base_version give one new version and one `RulebookStale`. The SHA-256 is of the very
//! bytes kept (18992 L2), made here and nowhere else. `dev_flow_settings` keeps a project's
//! `ai_lang`, the one language the AI reads its rules in (the latest row; none: zh-TW). All
//! three only added, with the same three triggers. The upgrade step makes the tables and writes
//! version 1 of 一般開發 from [`BUILTIN_GENERAL`] in the same transaction (3.3 r3's shared
//! rule: a step is its CREATE TABLEs and the rows that step needs, nothing else; 18992 N1: the
//! content is a constant of the program, never SQL written by hand). Changing the built-in
//! content later is a new step adding a version, never a change to version 1.
//!
//! **Version 8** (FLOW 2.2 做法 r3; 18992 r1 L1-L3 N1 N2, aeb5c r3 L1): which rulebook an item
//! follows and what changing it asks. `rulebook_assigns` names a rulebook for a project or an
//! item (NULL: the level above's), the latest row of a target in force; `task_rules` a task's
//! own added rules (the latest row; an empty list none); `backfills` a review a unit walked past
//! before the rules put it there (補審), confirmed by the person, and `backfill_steps` the step
//! that walked it (18992 L2: done is read from the steps, never by changing a row);
//! `rulebook_names` a rulebook's names after the first, `rulebook_marks` its deleted /
//! undeleted marks with the targets a delete moved; `step_langs` the ai_lang a step's words were
//! made in; `review_calls` a small item's review sent once a round (18992 L1: its primary key
//! refuses a second one). All only added, with the same three triggers. The step also writes
//! version 1 of 快速通道 and 嚴格 from [`BUILTIN_FAST`] and [`BUILTIN_STRICT`] (18992 N1).
//!
//! **Version 9, [`V_LOOKBACKS`]** (FLOW 3.2.3 做法 r4 §2, 回頭看): `lookbacks`, a row each 回頭看單 a seat
//! hands in on a task at its fifth cell, `ok` or `partial` (some letters not closed): what aibd
//! reckoned itself when it took the sheet (the main item's done share, where the project's other
//! seats are, the tasks they moved since this seat last looked back, the ids of the letters it had
//! not read), what the AI wrote (its adjustment, suggestions, how it handled each letter, its
//! summary) and the ids aibd closed or could not. Only added, with the same three triggers; its
//! event is `dev_flow.lookback`. A version 8 file only gets the table.
//!
//! **Version 10, [`V_DRAFTS`]** (FLOW 4.1 做法 r3; 18992 r2, aeb5c r3): a project's talk and its
//! draft. `project_threads`: the project's one thread (a free thread of aibd's threads) and the
//! seat that collects its points (收整理); a new collector is a new row, the project's last row is
//! in force and its thread never changes. `points`: a point a row a rev (改 = the next rev, the
//! old rev stays). `drafts`: a version of the project's draft, made by aibd from the last rev of
//! each point; `draft_locks`: a draft confirmed, under the draft's own id, so a draft is locked
//! once (the INSERT trigger and the key both refuse a second row). `point_puts`: each write of a
//! point under `<point>:<rev>`, so its event tells the page (18992 4.1 r1 L1). All five only
//! added, with the same three triggers. It comes after versions 7 to 9 ([`V_RULEBOOKS`],
//! [`V_RULEBOOK_OF`], [`V_LOOKBACKS`]): a version 9 file only gets the five tables
//! (`from < V_DRAFTS`), an older one the steps before this first.
//!
//! **Version 11, [`V_RESOURCE_MORE`]** (FLOW 乙段 3.4 其餘 做法 r3 §2-§4; 18992 r1 L2): the build
//! and merge queues as their events (`queue_events`: a position is worked out from them again,
//! never kept and changed, so a restart reads the same queue), the build commands heard from a
//! seat with no build place (`queue_bypass`, a class id, never the command's text), the person's
//! list of coordinator seats (`coordinators`, the last row in force), and what was listed and
//! cleaned in a seat's folder (`cleanup_lists`, `cleanups`). All only added, with the same three
//! triggers. It comes after [`V_DRAFTS`]: a version 10 file only gets the five tables
//! (`from < V_RESOURCE_MORE`), an older one the steps before this first.
//!
//! **Version 12, [`V_PROPOSALS`]** (FLOW 3.3.5 做法 r3 §6, §8; 18992 r1 M3): `proposals`, a task
//! the person proposes under a small item (a change of its words is a new `rev` of the same id),
//! and `estimates`, the minutes the small item's writer gives one rev of it. Neither touches
//! `items`: a proposal becomes an item only when the person accepts it in the owner's window
//! ([`FlowDb::accept_proposal`]), so nothing claims it before. An estimate counts only for the
//! rev it names: the words changed after it, it no longer does. The item an accept writes has
//! the id [`item_of_proposal`] gives, so a proposal is accepted once. Both only added, with the
//! same three triggers. It comes after [`V_RESOURCE_MORE`]: a version 11 file only gets the two
//! tables (`from < V_PROPOSALS`), an older one the steps before this first, all in the one
//! transaction of its `user_version` ([`upgrade`]). Once a file is at this version an older
//! aibd does not open it (`Newer`, the file left as it is).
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
//! a project never broken down; the tree read, a claim and 5.2 read it. [`V_SPLIT`] is the step
//! after [`V_PROPOSALS`] (`from < V_SPLIT`).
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
//! same three triggers. [`V_SUMMARY`] is the step after [`V_SPLIT`] (`from < V_SUMMARY`).
//!
//! **Version 15, [`V_FOUR`]** (FLOW 乙段 6.2 做法 r2; afb95 r1/r2, aeb5c r1/r2, 18992 r1/r2): the
//! four features. `waits`: one list of what waits for the person (等你), a row a question; a
//! question asked again with other words is a new row of the same `key`, and only the latest row
//! of a key is answered (內容變了重問). `wait_answers`: an answer, once a wait; a list, never a
//! consent (afb95 N1): no window is skipped for it. `usage_counts`: the usage aibd counted, by
//! brand (6.2.3); `milli` none when the brand has no conversion (not counted toward the limit).
//! `rollbacks`: a 一鍵退回 begun (the project locked while it has no end), the heads it binds;
//! `rollback_ends`: how it ended, the snapshot S and the new head R when made. All five only
//! added, with the same three triggers. [`V_FOUR`] is the step after [`V_SUMMARY`]
//! (`from < V_FOUR`).
//!
//! **Version 16, [`V_CLEAN_DUE`]** (FLOW 乙段 6.3 合版後清理 做法 r2; aeb5c r1/r2, afb95 r1/r2; 15
//! is 6.2's [`V_FOUR`]): what a seat leaves behind once its small item is merged in.
//! `worktree_lists`: the seat's copy listed when a ticket is claimed and when it is handed in
//! (files no index names, the copy's own branches; aibd's own JSON and its SHA-256).
//! `afterclean_marks`: what happened to an item here, a row each (`merged`: 合回 and the head
//! it left, the 主線 a branch is held to; `listed`: a cleanup list made for it; `confirmed`).
//! `file_trash`: a file moved into AIB's trash, under a name aibd made, with where it was.
//! `branch_trash`: a branch of a seat's copy waiting seven days to be deleted, at the head it had.
//! `trash_ends`: how one of those ended (restored, purged, deleted, kept and why), once a row.
//! All five only added, with the same three triggers. [`V_CLEAN_DUE`] is the step after
//! [`V_FOUR`] (`from < V_CLEAN_DUE`).
//!
//! **Version 17, [`V_GRAPH`]** (FLOW 2.3 圖與格子 做法 r3 §1; aeb5c r1-r3, 18992 r1): where a
//! person put a graph's cells. `graph_layouts`: a row each time a page saves one (a graph_ref
//! `rulebook:<id>`, its version, `free` with the positions or `snap` with none); the latest row
//! of a version is the one in force, and a version with no row reads the nearest earlier one,
//! carried by key ([`FlowDb::layout_for`], 18992 r1 L2). A layout is never a version: nothing
//! of a rulebook changes with it. Only added, with the same three triggers. [`V_GRAPH`] is the
//! step after [`V_CLEAN_DUE`] (`from < V_GRAPH`). A cell keeps its `settings` and `exits` in
//! `cells_json` only when it has them, so a version written before reads and hashes the same.
//! **Version 18, [`V_COUNCIL`]** (FLOW 乙段 2.5 遇事不決 做法 r3; aeb5c r1-r3, afb95 r1/r2,
//! 18992 r1): a council asked about an
//! item. `councils`: one a row, its settings as aibd checked them. `council_members`: who was
//! asked (a seat or an outside brand) and, for an author left out, why. `council_answers`: one
//! answer a member. `council_marks`: what happened to a member or the council, a kind once each
//! (`timed_out`, `not_sent`, `too_few`, `summarizer_called`, `summarizer_failed`, `went`, `you_ok`,
//! `you_back`); every deadline is worked out from these rows only (18992 r1 L1).
//! `council_conclusions`: the summarizer's, once. `council_combos`: a named list of members.
//! `council_sends`: what went to an outside brand, its whole text kept here (R32). All seven only
//! added, with the same three triggers; a member's answer, its marks, a conclusion and a send are
//! written in one IMMEDIATE transaction that read the council first ([`FlowDb::council_apply`],
//! 18992 r1 L2). [`V_COUNCIL`] is the step after [`V_GRAPH`] (`from < V_COUNCIL`).
//!
//! **Version 19, [`V_CUSTOM`]** (FLOW 2.4 自己創造格子 做法 r4; afb95 r1/r3/r4, aeb5c r1/r3, 18992
//! r1): the person's own cells and the flow's gate on a seat's tools ([`custom`]).
//! `custom_cells`: a cell made, its id. `custom_cell_versions`: every version of it whole (its body
//! as JSON and the SHA-256 of those bytes, its name as names are compared), numbered in one
//! IMMEDIATE transaction under the primary key (cell, version) (18992 2.1 L1).
//! `custom_cell_proposals`: a cell an AI seat proposed; `proposal_marks`: the person took it (the
//! cell it made) or turned it down, once a proposal. `step_customs`: the version of a custom cell a
//! step entered it at, written by the step's own write ([`move_in`]). `guard_answers`: the person
//! let the 問你 before a custom cell go, the step that entered that 問你, the cell, the version
//! shown and its classes; only the page's act writes it (afb95 r3 L3). `tool_refusals`: a
//! seat's tool refused by the gate, a row a seat, tool, reason and minute with how many times
//! (afb95 r4 N1: the row of the minute counts up, the one change its triggers let through; an
//! earlier minute's row never changes). The first six only added, with the same three
//! triggers. [`V_CUSTOM`] is the step after [`V_COUNCIL`] (`from < V_CUSTOM`).
//!
//! **Version 20, [`V_DRY`]** (FLOW 2.6 做法 r2 §2; aeb5c r1/r2, 18992 r1): the shared dry run
//! engine's two tables ([`dry`]). `run_modes`: a run's mode (`real` or `dry`), written once when
//! the run starts (a task's claim) and never again; a run with no row is refused by whatever
//! reads it (R25, r2 L1). The step itself writes `real` for every task that started before it,
//! so no running task is left with no mode. `dry_records`: what a dry run would have done, one
//! row an action, nothing done. Both only added. [`V_DRY`] is the step after [`V_CUSTOM`].
//!
//! **Version 21, [`V_REPORT`]** (FLOW 2.4.4 做法 r4 §3; 18992 r2 L5 L6): `cell_reports`, what a
//! task's writer said of the person's own cell it works (`ok` or `not_ok`, in its own words),
//! the step that entered the cell, the cell and the version it entered at. Only added; an `ok`
//! that moves the task is written with its step in one transaction ([`FlowDb::cell_report`]).
//! [`V_REPORT`] is the step after [`V_DRY`].
//!
//! **Version 22, [`V_CALLS`]** (FLOW 2.4.5 B 做法 r5 §1, §3): `seat_calls`, what each seat is
//! called to do, a row each time a call turns on or off; `seat_calls_sent`, the calls whose
//! letter is in the message library; `head_seen`, the head a reviewer found for a done whose
//! work had changed. Only added ([`calls`]). [`V_CALLS`] is the step after [`V_REPORT`].
//!
//! **Version 23, [`V_NOTES`]** (FLOW 3.3.3 做法 補 r4, r5): `notes`, what the person writes down
//! on an item for the AI that works it; `note_sent`, a note handed to a seat in an answer;
//! `note_acks`, how the seat took it; `note_wakes`, a letter that told an idle seat there are
//! some. Only added ([`notes`]). [`V_NOTES`] is the step after [`V_CALLS`].
//!
//! **Version 24, [`V_ROUNDS`]** (FLOW 3.3.4 做法 r1 to r4): `rounds`, a seat's turn that worked
//! the flow, with its times and its tokens; `round_shares`, what of them goes to an item and a
//! cell. Only added ([`rounds`]). [`V_ROUNDS`] is the step after [`V_NOTES`].
//!
//! **Version 25, [`V_FOLDERS`]** (FLOW 2.4.5 B 做法 r12a to r12c): `project_folders`, the folder a
//! project's work is merged into. Only added ([`folders`]); the step after [`V_ROUNDS`].
//!
//! **Version 26, [`V_ITEM_INDEXES`]** (FLOW 3.3.10 做法 r2): the indexes `steps_of` and
//! `tickets_of`, so an item's steps and tickets are found by the item: without them an item with
//! no step yet was looked for through every step there is. No row and no table changes; the step
//! after [`V_FOLDERS`].
//!
//! **Version 27, [`V_TESTERS`]** (FLOW 2.4.6 做法 r9 §7): `item_testers`, the seat named to test a
//! task; `guard_seats`, the seat a yes on a 問你 was given for; `tester_waits` and their ends;
//! `report_dones`, the done a report is about; `cell_report_runs`, the receipt it named;
//! `cell_not_runs` and `cell_not_run_plans`, the cells the person said not to run;
//! `receipt_rows` ([`receipts`]), what became of the receipts a seat asked for. Only added
//! ([`testers`]); the step after [`V_ITEM_INDEXES`].
//!
//! **Version 28, [`V_RUN_ASIDES`]** (FLOW 2.1.5): `run_asides`, the runs of a test command the
//! person set aside ([`run_asides`]). Only added; the step after [`V_TESTERS`].
//!
//! Same shape as [`crate::MessageDb`]: one writer thread, read connections per call.

use crate::{Result, StoreError};
use aib_core::graph::{Branch, Exits, Fail, Label, Node, Setting, Verdict, When};
use rusqlite::{
    params, Connection, OpenFlags, OptionalExtension, Row, Transaction, TransactionBehavior,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

pub mod calls;
pub mod cells;
pub mod custom;
pub mod dry;
pub mod folders;
pub mod layers;
pub mod marks;
pub mod not_runs;
pub mod notes;
mod reader;
pub mod receipts;
pub mod rounds;
pub mod run_asides;
pub mod testers;
pub mod walked;

/// Version 7 (FLOW 2.1): the rulebooks, their versions and a project's ai_lang.
pub const V_RULEBOOKS: i64 = 7;
/// Version 8 (FLOW 2.2): which rulebook an item follows and what changing it asks.
pub const V_RULEBOOK_OF: i64 = 8;
/// The version that adds `lookbacks` (FLOW 3.2.3): the one name of its number, so a merge that
/// takes another number before it renumbers this line only.
pub const V_LOOKBACKS: i64 = 9;
/// The version that made the talk and draft tables (FLOW 4.1); named on its own so a later
/// merge numbers it again in one place.
pub const V_DRAFTS: i64 = 10;
/// The version that added 3.4.1-3.4.4's tables (queues, bypasses, coordinators, cleanups;
/// FLOW 乙段 3.4 其餘), after [`V_DRAFTS`]; named so a later merge renumbers it in one place.
pub const V_RESOURCE_MORE: i64 = 11;
/// The version that adds `proposals` and `estimates` (FLOW 3.3.5), after [`V_RESOURCE_MORE`];
/// named so a later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_PROPOSALS: i64 = 12;
/// The version that made the breakdown tables (FLOW 5.1.1-5.1.3), after [`V_PROPOSALS`];
/// named so a later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_SPLIT: i64 = 13;
/// The version that made the summary and team tables (FLOW 5.2.1, 5.2.2, 5.2.4), after
/// [`V_SPLIT`]; named so a later merge renumbers it in one place, the steps staying in
/// [`migrate`]'s order.
pub const V_SUMMARY: i64 = 14;
/// The version that made the tables of the four features (FLOW 乙段 6.2: waits, their answers,
/// usage counted, a rollback and its end), after [`V_SUMMARY`]; named so a later merge renumbers
/// it in one place, the steps staying in [`migrate`]'s order.
pub const V_FOUR: i64 = 15;
/// The version that made the after-merge cleanup tables (FLOW 乙段 6.3), after [`V_FOUR`];
/// named so a later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_CLEAN_DUE: i64 = 16;
/// The version that made `graph_layouts` (FLOW 2.3), after [`V_CLEAN_DUE`]; named so a later
/// merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_GRAPH: i64 = 17;
/// The version that made the council tables (FLOW 乙段 2.5 遇事不決), after [`V_GRAPH`];
/// named so a later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_COUNCIL: i64 = 18;
/// The version that made the custom cell and tool gate tables (FLOW 2.4 自己創造格子), after
/// [`V_COUNCIL`]; named so a later merge renumbers it in one place, the steps staying in
/// [`migrate`]'s order.
pub const V_CUSTOM: i64 = 19;
/// The version that made the dry run tables (FLOW 2.6 乾跑), after [`V_CUSTOM`]; named so a
/// later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_DRY: i64 = 20;
/// The version that made `cell_reports` (FLOW 2.4.4 自訂格子放進規章), after [`V_DRY`]; named so
/// a later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_REPORT: i64 = 21;
/// The version that made the calls' tables (FLOW 2.4.5 B 誰該動就叫誰), after [`V_REPORT`];
/// named so a later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_CALLS: i64 = 22;
/// The version that made the notes' tables (FLOW 3.3.3 記一筆), after [`V_CALLS`]; named so a
/// later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_NOTES: i64 = 23;
/// The version that made the rounds' tables (FLOW 3.3.4 每一席的用量), after [`V_NOTES`]; named
/// so a later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_ROUNDS: i64 = 24;
/// The version that made `project_folders` (FLOW 2.4.5 B), after [`V_ROUNDS`]; named so a later
/// merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_FOLDERS: i64 = 25;
/// The version that made the indexes of `steps` and `tickets` by item (FLOW 3.3.10), after
/// [`V_FOLDERS`]; named so a later merge renumbers it in one place, the steps staying in
/// [`migrate`]'s order.
pub const V_ITEM_INDEXES: i64 = 26;
/// The version that made the testers' tables (FLOW 2.4.6), after [`V_ITEM_INDEXES`]; named so a
/// later merge renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_TESTERS: i64 = 27;
/// The version that made `run_asides` (FLOW 2.1.5), after [`V_TESTERS`]; named so a later merge
/// renumbers it in one place, the steps staying in [`migrate`]'s order.
pub const V_RUN_ASIDES: i64 = 28;
/// `PRAGMA user_version` this build writes and reads.
pub const FLOW_SCHEMA: i64 = V_RUN_ASIDES;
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

/// Version 7 (FLOW 2.1 做法 r2 §2): the rulebooks, their versions and a project's ai_lang.
/// `rulebooks.name` is a word key for a built-in one; `rulebook_versions.id` is
/// [`version_id`] (its event's id), `note` what made it ([`NOTE_EDIT`] …), `sha256` the hex
/// SHA-256 of `cells_json` as kept; `dev_flow_settings` a row each time a project's ai_lang is
/// set (the latest is in force).
const TABLES_V7: &str = "
CREATE TABLE rulebooks (
    id      TEXT PRIMARY KEY,
    name    TEXT NOT NULL,
    builtin INTEGER NOT NULL,
    at      TEXT NOT NULL
);
CREATE TABLE rulebook_versions (
    id         TEXT NOT NULL UNIQUE,
    rulebook   TEXT NOT NULL,
    version    INTEGER NOT NULL,
    cells_json TEXT NOT NULL,
    sha256     TEXT NOT NULL,
    by         TEXT NOT NULL,
    at         TEXT NOT NULL,
    note       TEXT NOT NULL,
    journaled  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (rulebook, version)
);
CREATE TABLE dev_flow_settings (
    id        TEXT PRIMARY KEY,
    project   TEXT NOT NULL,
    ai_lang   TEXT NOT NULL,
    by        TEXT NOT NULL,
    at        TEXT NOT NULL,
    journaled INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX dev_flow_settings_of ON dev_flow_settings (project);
";

/// Version 8 (FLOW 2.2 做法 r3): see the module text. `rulebook_assigns.target` is a project's
/// or an item's id; `backfills.unit_kind` is `minor` or `task`, `cell` the review's kind;
/// `review_calls.round` names the done tickets a small item's review is about.
const TABLES_V8: &str = "
CREATE TABLE rulebook_assigns (
    id        TEXT PRIMARY KEY,
    project   TEXT NOT NULL,
    target    TEXT NOT NULL,
    rulebook  TEXT,
    by        TEXT NOT NULL,
    at        TEXT NOT NULL,
    journaled INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX rulebook_assigns_of ON rulebook_assigns (target);
CREATE TABLE task_rules (
    id         TEXT PRIMARY KEY,
    item       TEXT NOT NULL,
    rules_json TEXT NOT NULL,
    by         TEXT NOT NULL,
    at         TEXT NOT NULL
);
CREATE INDEX task_rules_of ON task_rules (item);
CREATE TABLE backfills (
    id        TEXT PRIMARY KEY,
    project   TEXT NOT NULL,
    unit_kind TEXT NOT NULL,
    unit      TEXT NOT NULL,
    cell      TEXT NOT NULL,
    rulebook  TEXT NOT NULL,
    version   INTEGER NOT NULL,
    at        TEXT NOT NULL
);
CREATE TABLE backfill_steps (
    step     TEXT PRIMARY KEY,
    backfill TEXT NOT NULL
);
CREATE TABLE rulebook_names (
    id        TEXT PRIMARY KEY,
    rulebook  TEXT NOT NULL,
    name      TEXT NOT NULL,
    by        TEXT NOT NULL,
    at        TEXT NOT NULL,
    journaled INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE rulebook_marks (
    id         TEXT PRIMARY KEY,
    rulebook   TEXT NOT NULL,
    kind       TEXT NOT NULL,
    moved_json TEXT NOT NULL,
    by         TEXT NOT NULL,
    at         TEXT NOT NULL,
    journaled  INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE step_langs (
    step    TEXT PRIMARY KEY,
    ai_lang TEXT NOT NULL
);
CREATE TABLE review_calls (
    unit  TEXT NOT NULL,
    cell  TEXT NOT NULL,
    round TEXT NOT NULL,
    step  TEXT NOT NULL,
    at    TEXT NOT NULL,
    PRIMARY KEY (unit, cell, round)
);
";

/// Version 9, [`V_LOOKBACKS`] (FLOW 3.2.3 做法 r4 §2): a 回頭看單 a row. `done_pct`, `others_now_json`,
/// `others_moved_json` and `unread_ids_json` are aibd's, reckoned when it took the sheet; `adjust`,
/// `suggestions_json`, `no_suggestions`, `read_json` (`[{id, rev, how}]`) and `summary` the AI's;
/// `closed_ids_json` and `failed_ids_json` the letters aibd closed and could not; `status` `ok` or
/// `partial`.
const TABLES_V9: &str = "
CREATE TABLE lookbacks (
    id                TEXT PRIMARY KEY,
    task              TEXT NOT NULL,
    run               TEXT NOT NULL,
    who               TEXT NOT NULL,
    done_pct          INTEGER NOT NULL,
    others_now_json   TEXT NOT NULL,
    others_moved_json TEXT NOT NULL,
    unread_ids_json   TEXT NOT NULL,
    adjust            TEXT NOT NULL,
    suggestions_json  TEXT NOT NULL,
    no_suggestions    INTEGER NOT NULL,
    read_json         TEXT NOT NULL,
    closed_ids_json   TEXT NOT NULL,
    failed_ids_json   TEXT NOT NULL,
    status            TEXT NOT NULL,
    summary           TEXT NOT NULL,
    at                TEXT NOT NULL,
    journaled         INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX lookbacks_of ON lookbacks (task);
CREATE INDEX lookbacks_by ON lookbacks (who);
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

/// Version [`V_RESOURCE_MORE`] (FLOW 乙段 3.4 其餘 做法 r3 §2-§4): the queues as what happened
/// to them, never a position kept and changed (18992 L2): `queue_events` a row a join, leave,
/// release (aibd let a stopped seat's place go), urgent, stop_asked, turn, asked (30 minutes
/// waited) or answered, in rowid order; where a seat stands is worked out from them again each
/// time. `said` is what the AI said of the machine (AI 說的, never judged on); `word` an answer's
/// code. `queue_bypass` a build command heard from a seat with no build place: the command's
/// class id only, never its text (aeb5c r1 M1). `coordinators` the person's list of seats that
/// may mark a task urgent, a row each time it is set (the last one is in force). `cleanup_lists`
/// what aibd listed as safe to clean in one seat's folder, with the folder's (dev, ino) when it
/// was listed (afb95 r2 N2: a confirm names the list, never a path); `cleanups` what a confirm
/// deleted or left, and how big.
const TABLES_V11: &str = "
CREATE TABLE queue_events (
    id       TEXT PRIMARY KEY,
    kind     TEXT NOT NULL,
    lane     TEXT NOT NULL,
    host     TEXT NOT NULL,
    project  TEXT NOT NULL,
    task     TEXT NOT NULL,
    seat     TEXT NOT NULL,
    urgent   INTEGER NOT NULL,
    said     TEXT,
    word     TEXT,
    wrote_by TEXT NOT NULL,
    at_ms    INTEGER NOT NULL,
    at       TEXT NOT NULL
);
CREATE TABLE queue_bypass (
    id    TEXT PRIMARY KEY,
    seat  TEXT NOT NULL,
    class TEXT NOT NULL,
    task  TEXT,
    at_ms INTEGER NOT NULL,
    at    TEXT NOT NULL
);
CREATE TABLE coordinators (
    id     TEXT PRIMARY KEY,
    seats  TEXT NOT NULL,
    set_by TEXT NOT NULL,
    at     TEXT NOT NULL
);
CREATE TABLE cleanup_lists (
    id       TEXT PRIMARY KEY,
    seat     TEXT NOT NULL,
    root     TEXT NOT NULL,
    root_dev TEXT NOT NULL,
    root_ino TEXT NOT NULL,
    entries  TEXT NOT NULL,
    at_ms    INTEGER NOT NULL,
    at       TEXT NOT NULL
);
CREATE TABLE cleanups (
    id     TEXT PRIMARY KEY,
    list   TEXT NOT NULL,
    seat   TEXT NOT NULL,
    name   TEXT NOT NULL,
    bytes  INTEGER NOT NULL,
    result TEXT NOT NULL,
    at     TEXT NOT NULL
);
CREATE INDEX cleanups_of ON cleanups (list);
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

/// Version [`V_FOUR`] (FLOW 6.2 做法 r2 §1-§4). A wait's `key` names the one question (a held
/// step's, a limit's 80 %), `content_json` what it says now and `content_sha256` its SHA-256;
/// `step_json` the step a wait holds (`{item, who, from, to}`; none: it holds no step). An
/// answer's `content_sha256` is the one the person answered. A usage row's `milli` is in the
/// project's own unit of `budget_milli` (none: the brand has no conversion). A rollback's `b` is
/// the head it goes back to and `h` the one it takes back from (for 取消退回: the rollback's
/// parent and its head), `c` the author's branch head bound in the window, `n` its number for
/// its item (1-9999, aibd's); `undo_of` the rollback it takes back. An end's `result` is
/// `done` or `stopped` (with `reason`) or `interrupted`; `snapshot` S and `made` R as made.
const TABLES_FOUR: &str = "
CREATE TABLE waits (
    id             TEXT PRIMARY KEY,
    project        TEXT NOT NULL,
    item           TEXT,
    kind           TEXT NOT NULL,
    key            TEXT NOT NULL,
    content_json   TEXT NOT NULL,
    content_sha256 TEXT NOT NULL,
    step_json      TEXT,
    made_at        TEXT NOT NULL,
    journaled      INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX waits_of ON waits (project, key);
CREATE TABLE wait_answers (
    id             TEXT PRIMARY KEY,
    wait           TEXT NOT NULL UNIQUE,
    answer         TEXT NOT NULL,
    content_sha256 TEXT NOT NULL,
    by             TEXT NOT NULL,
    at             TEXT NOT NULL,
    journaled      INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE usage_counts (
    id      TEXT PRIMARY KEY,
    project TEXT NOT NULL,
    item    TEXT,
    brand   TEXT NOT NULL,
    milli   INTEGER,
    at      TEXT NOT NULL
);
CREATE INDEX usage_counts_of ON usage_counts (project);
CREATE TABLE rollbacks (
    id          TEXT PRIMARY KEY,
    project     TEXT NOT NULL,
    item        TEXT NOT NULL,
    n           INTEGER NOT NULL,
    undo_of     TEXT,
    b           TEXT NOT NULL,
    h           TEXT NOT NULL,
    c           TEXT NOT NULL,
    list_sha256 TEXT NOT NULL,
    who         TEXT NOT NULL,
    at          TEXT NOT NULL,
    journaled   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (item, n)
);
CREATE INDEX rollbacks_of ON rollbacks (project);
CREATE TABLE rollback_ends (
    id        TEXT PRIMARY KEY,
    rollback  TEXT NOT NULL UNIQUE,
    result    TEXT NOT NULL,
    snapshot  TEXT,
    made      TEXT,
    reason    TEXT,
    at        TEXT NOT NULL,
    journaled INTEGER NOT NULL DEFAULT 0
);
";

/// Version [`V_CLEAN_DUE`] (FLOW 乙段 6.3 做法 r2 §1-§3). A list's `kind` is `claim` or `done`,
/// `list_json` aibd's own listing of the seat's copy and `sha256` its hex SHA-256. A mark's
/// `kind` is `merged` (`ref` the head 合回 left), `listed` or `confirmed` (`ref` the list id). A
/// file's `trash_name` is `<unix>-flow-<item>-<end of the list id>-<n>` in AIB's trash (afb95 r1
/// L2), `orig_path` the path under the copy it came from; `sha256` empty for a file too large to read whole. A
/// branch row is the copy's branch and the head it had when confirmed (afb95 r2 N2). An end's
/// `trash_row` is a `file_trash` or `branch_trash` id, `result` what happened, `why` the reason
/// code.
const TABLES_CLEAN_DUE: &str = "
CREATE TABLE worktree_lists (
    id        TEXT PRIMARY KEY,
    item      TEXT NOT NULL,
    ticket    TEXT NOT NULL,
    seat      TEXT NOT NULL,
    kind      TEXT NOT NULL,
    list_json TEXT NOT NULL,
    sha256    TEXT NOT NULL,
    at        TEXT NOT NULL
);
CREATE INDEX worktree_lists_of ON worktree_lists (item);
CREATE TABLE afterclean_marks (
    id    TEXT PRIMARY KEY,
    item  TEXT NOT NULL,
    kind  TEXT NOT NULL,
    ref   TEXT NOT NULL,
    at_ms INTEGER NOT NULL,
    at    TEXT NOT NULL
);
CREATE INDEX afterclean_marks_of ON afterclean_marks (item);
CREATE TABLE file_trash (
    id         TEXT PRIMARY KEY,
    item       TEXT NOT NULL,
    list       TEXT NOT NULL,
    seat       TEXT NOT NULL,
    trash_name TEXT NOT NULL UNIQUE,
    orig_path  TEXT NOT NULL,
    size       INTEGER NOT NULL,
    sha256     TEXT NOT NULL,
    at_ms      INTEGER NOT NULL,
    at         TEXT NOT NULL
);
CREATE TABLE branch_trash (
    id     TEXT PRIMARY KEY,
    item   TEXT NOT NULL,
    list   TEXT NOT NULL,
    seat   TEXT NOT NULL,
    branch TEXT NOT NULL,
    sha    TEXT NOT NULL,
    at_ms  INTEGER NOT NULL,
    at     TEXT NOT NULL
);
CREATE TABLE trash_ends (
    id        TEXT PRIMARY KEY,
    trash_row TEXT NOT NULL UNIQUE,
    result    TEXT NOT NULL,
    why       TEXT,
    at        TEXT NOT NULL
);
";

/// Version [`V_GRAPH`] (FLOW 2.3 做法 r3 §1). `graph_ref` is `rulebook:<id>` (AI Schedule's
/// `schedule:<id>` later), `version` the graph's version, `mode` `free` or `snap`,
/// `positions_json` `[{"key","x","y"}]` (`[]` for `snap`: snapped places are worked out every
/// time), `by` who saved it. `id` is `<graph_ref>@<version>#<n>`, `n` counting that version's
/// rows from 1.
const TABLES_GRAPH: &str = "
CREATE TABLE graph_layouts (
    id             TEXT PRIMARY KEY,
    graph_ref      TEXT NOT NULL,
    version        INTEGER NOT NULL,
    mode           TEXT NOT NULL,
    positions_json TEXT NOT NULL,
    by             TEXT NOT NULL,
    at             TEXT NOT NULL
);
CREATE INDEX graph_layouts_of ON graph_layouts (graph_ref, version);
";

/// Version [`V_COUNCIL`] (FLOW 乙段 2.5 做法 r3 §1-§3). A council's `cell` is the rulebook cell
/// it stands in (none: the card's or a station's button, which records and moves no step) and
/// `station` the station its button was pressed at; `settings_json` the settings aibd checked,
/// `opened_ms` the wall clock a seat member's deadline and the send deadline count from. A
/// member's `kind` is `seat` or `external`, `member` the seat's id or `ext_<n>_<brand>`,
/// `excluded` the reason it was left out (`author`). An answer's `words` is its characters. A
/// mark's `member` is empty for a mark of the whole council. A send keeps the whole `text` that
/// was written to the outside seat and its SHA-256, the owner check's ticket in `ticket`.
const TABLES_COUNCIL: &str = "
CREATE TABLE councils (
    id            TEXT PRIMARY KEY,
    project       TEXT NOT NULL,
    item          TEXT NOT NULL,
    cell          TEXT,
    station       TEXT,
    settings_json TEXT NOT NULL,
    by            TEXT NOT NULL,
    opened_ms     INTEGER NOT NULL,
    opened_at     TEXT NOT NULL
);
CREATE INDEX councils_of ON councils (project);
CREATE TABLE council_members (
    id       TEXT PRIMARY KEY,
    council  TEXT NOT NULL,
    member   TEXT NOT NULL,
    kind     TEXT NOT NULL,
    brand    TEXT NOT NULL,
    excluded TEXT,
    at       TEXT NOT NULL,
    UNIQUE (council, member)
);
CREATE TABLE council_answers (
    id      TEXT PRIMARY KEY,
    council TEXT NOT NULL,
    member  TEXT NOT NULL,
    text    TEXT NOT NULL,
    words   INTEGER NOT NULL,
    at_ms   INTEGER NOT NULL,
    at      TEXT NOT NULL,
    UNIQUE (council, member)
);
CREATE TABLE council_marks (
    id      TEXT PRIMARY KEY,
    council TEXT NOT NULL,
    member  TEXT NOT NULL,
    kind    TEXT NOT NULL,
    by      TEXT NOT NULL,
    at_ms   INTEGER NOT NULL,
    at      TEXT NOT NULL,
    UNIQUE (council, member, kind)
);
CREATE INDEX council_marks_of ON council_marks (council);
CREATE TABLE council_conclusions (
    id        TEXT PRIMARY KEY,
    council   TEXT NOT NULL UNIQUE,
    verdict   TEXT NOT NULL,
    body_json TEXT NOT NULL,
    by        TEXT NOT NULL,
    at        TEXT NOT NULL
);
CREATE TABLE council_combos (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    name_key     TEXT NOT NULL UNIQUE,
    members_json TEXT NOT NULL,
    by           TEXT NOT NULL,
    at           TEXT NOT NULL
);
CREATE TABLE council_sends (
    id          TEXT PRIMARY KEY,
    council     TEXT NOT NULL,
    member      TEXT NOT NULL,
    brand       TEXT NOT NULL,
    text        TEXT NOT NULL,
    text_sha256 TEXT NOT NULL,
    chars       INTEGER NOT NULL,
    est_usage   INTEGER NOT NULL,
    ticket      TEXT NOT NULL,
    by          TEXT NOT NULL,
    at_ms       INTEGER NOT NULL,
    at          TEXT NOT NULL,
    UNIQUE (council, member)
);
";

/// Version [`V_CUSTOM`] (FLOW 2.4 做法 r4 §1-§3). A version's `id` is `<cell>@<version>`,
/// `name_key` its name as names are compared (trim, lower case, the rulebooks' one function),
/// `body_json` the body aibd checked and `sha256` that of those bytes. A proposal's `at_ms` is the
/// wall clock its minute is counted from (no timer). A mark's `kind` is `accepted` (with the cell
/// it made) or `declined`. A guard answer's `step` is the step that entered the 問你, `classes`
/// the JSON list of the version's classes shown. A refusal's `minute` is the wall clock's minute
/// (ms / 60000), `times` how many times in it; `item` and `cell` those of the first one.
const TABLES_CUSTOM: &str = "
CREATE TABLE custom_cells (
    id TEXT PRIMARY KEY,
    by TEXT NOT NULL,
    at TEXT NOT NULL
);
CREATE TABLE custom_cell_versions (
    id        TEXT NOT NULL UNIQUE,
    cell      TEXT NOT NULL,
    version   INTEGER NOT NULL,
    name_key  TEXT NOT NULL,
    body_json TEXT NOT NULL,
    sha256    TEXT NOT NULL,
    by        TEXT NOT NULL,
    at        TEXT NOT NULL,
    PRIMARY KEY (cell, version)
);
CREATE INDEX custom_cell_versions_name ON custom_cell_versions (name_key);
CREATE TABLE custom_cell_proposals (
    id        TEXT PRIMARY KEY,
    seat      TEXT NOT NULL,
    body_json TEXT NOT NULL,
    sha256    TEXT NOT NULL,
    at_ms     INTEGER NOT NULL,
    at        TEXT NOT NULL
);
CREATE INDEX custom_cell_proposals_of ON custom_cell_proposals (seat);
CREATE TABLE proposal_marks (
    id       TEXT PRIMARY KEY,
    proposal TEXT NOT NULL UNIQUE,
    kind     TEXT NOT NULL,
    cell     TEXT,
    by       TEXT NOT NULL,
    at       TEXT NOT NULL
);
CREATE TABLE step_customs (
    step    TEXT PRIMARY KEY,
    cell    TEXT NOT NULL,
    version INTEGER NOT NULL
);
CREATE TABLE guard_answers (
    step    TEXT PRIMARY KEY,
    item    TEXT NOT NULL,
    cell    TEXT NOT NULL,
    version INTEGER NOT NULL,
    classes TEXT NOT NULL,
    done    TEXT,
    by      TEXT NOT NULL,
    at      TEXT NOT NULL
);
CREATE TABLE tool_refusals (
    id      TEXT PRIMARY KEY,
    seat    TEXT NOT NULL,
    item    TEXT,
    cell    TEXT,
    tool    TEXT NOT NULL,
    classes TEXT NOT NULL,
    reason  TEXT NOT NULL,
    minute  INTEGER NOT NULL,
    times   INTEGER NOT NULL,
    at      TEXT NOT NULL,
    UNIQUE (seat, tool, reason, minute)
);
CREATE INDEX tool_refusals_of ON tool_refusals (item);
";

/// Version [`V_DRY`] (FLOW 2.6 做法 r2 §2). `run_modes.mode` is `real` or `dry`; `at` when the
/// run started. A dry record's `action` is the class or aibd's own action, `what` / `place` /
/// `size` what it would have done, where and how much (`size` none: not counted).
const TABLES_DRY: &str = "
CREATE TABLE run_modes (
    run  TEXT PRIMARY KEY,
    mode TEXT NOT NULL CHECK (mode IN ('real', 'dry')),
    at   TEXT NOT NULL
);
CREATE TABLE dry_records (
    id     TEXT PRIMARY KEY,
    run    TEXT NOT NULL,
    cell   TEXT,
    action TEXT NOT NULL,
    what   TEXT NOT NULL,
    place  TEXT NOT NULL,
    size   INTEGER,
    at     TEXT NOT NULL
);
CREATE INDEX dry_records_of ON dry_records (run);
";

/// Version [`V_REPORT`] (FLOW 2.4.4 做法 r4 §3). `step` is the step that entered the cell, `cell`
/// and `version` the person's cell as that step kept them, `said` the seat's own words, `done`
/// the done an `ok` is about (none: not handed in yet, or a `not_ok`).
const TABLES_REPORT: &str = "
CREATE TABLE cell_reports (
    id      TEXT PRIMARY KEY,
    step    TEXT NOT NULL,
    item    TEXT NOT NULL,
    cell    TEXT NOT NULL,
    version INTEGER NOT NULL,
    result  TEXT NOT NULL CHECK (result IN ('ok', 'not_ok')),
    said    TEXT NOT NULL,
    seat    TEXT NOT NULL,
    done    TEXT,
    at      TEXT NOT NULL
);
CREATE INDEX cell_reports_of ON cell_reports (step);
";

/// Version [`V_CALLS`] (FLOW 2.4.5 B 做法 r5 §1, §3). `act` is what the seat is to do, `about` the
/// ticket it is about and `step` the item's last step (none: no ticket, not claimed yet). The
/// three carry no event: who is called is no proof of the flow.
const TABLES_CALLS: &str = "
CREATE TABLE seat_calls (
    id    TEXT PRIMARY KEY,
    seat  TEXT NOT NULL,
    item  TEXT NOT NULL,
    act   TEXT NOT NULL,
    about TEXT,
    step  TEXT,
    state TEXT NOT NULL CHECK (state IN ('on', 'off')),
    how   TEXT NOT NULL CHECK (how IN ('letter', 'reply')),
    why   TEXT NOT NULL,
    at    TEXT NOT NULL
);
CREATE INDEX seat_calls_of ON seat_calls (seat, item, act);
CREATE TABLE seat_calls_sent (
    call TEXT PRIMARY KEY,
    at   TEXT NOT NULL
);
CREATE TABLE head_seen (
    id   TEXT PRIMARY KEY,
    done TEXT NOT NULL,
    head TEXT NOT NULL,
    at   TEXT NOT NULL
);
CREATE INDEX head_seen_of ON head_seen (done);
";

/// Version [`V_NOTES`] (FLOW 3.3.3). `session` is the seat's conversation when the note was
/// handed to it (none: not reported yet). `note_wakes`' id names the seat, the notes the letter
/// was for and which time it is.
const TABLES_NOTES: &str = "
CREATE TABLE notes (
    id      TEXT PRIMARY KEY,
    project TEXT NOT NULL,
    item    TEXT NOT NULL,
    text    TEXT NOT NULL,
    by      TEXT NOT NULL,
    at      TEXT NOT NULL
);
CREATE INDEX notes_of ON notes (item);
CREATE TABLE note_sent (
    id      TEXT PRIMARY KEY,
    note    TEXT NOT NULL,
    seat    TEXT NOT NULL,
    session TEXT,
    at      TEXT NOT NULL
);
CREATE INDEX note_sent_of ON note_sent (note, seat);
CREATE TABLE note_acks (
    note     TEXT NOT NULL,
    seat     TEXT NOT NULL,
    how      TEXT NOT NULL,
    lookback TEXT NOT NULL,
    at       TEXT NOT NULL,
    PRIMARY KEY (note, seat)
);
CREATE TABLE note_wakes (
    id   TEXT PRIMARY KEY,
    seat TEXT NOT NULL,
    at   TEXT NOT NULL
);
";

/// Version [`V_ROUNDS`] (FLOW 3.3.4). The three counts are there together or not at all (the
/// program said none); `helpers` 1: they have those of the agents the seat started; `split` 1:
/// the round was of other items or cells too.
const TABLES_ROUNDS: &str = "
CREATE TABLE rounds (
    id           TEXT PRIMARY KEY,
    seat         TEXT NOT NULL,
    brand        TEXT NOT NULL,
    start_at     TEXT NOT NULL,
    end_at       TEXT NOT NULL,
    why          TEXT NOT NULL,
    output       INTEGER,
    fresh        INTEGER,
    reread       INTEGER,
    helpers      INTEGER NOT NULL
);
CREATE TABLE round_shares (
    round  TEXT NOT NULL,
    item   TEXT NOT NULL,
    cell   TEXT NOT NULL,
    role   TEXT NOT NULL CHECK (role IN ('write', 'review')),
    output INTEGER,
    fresh  INTEGER,
    reread INTEGER,
    split  INTEGER NOT NULL,
    PRIMARY KEY (round, item, cell, role)
);
CREATE INDEX round_shares_of ON round_shares (item);
";

/// Version [`V_FOLDERS`] (FLOW 2.4.5 B): the last row of a project counts.
const TABLES_FOLDERS: &str = "
CREATE TABLE project_folders (
    id          TEXT PRIMARY KEY,
    project     TEXT NOT NULL,
    folder      TEXT NOT NULL,
    owner       TEXT NOT NULL,
    by          TEXT NOT NULL,
    at          TEXT NOT NULL,
    left_claims TEXT NOT NULL
);
CREATE INDEX project_folders_of ON project_folders (project);
";

/// Version [`V_ITEM_INDEXES`] (FLOW 3.3.10): an index ends with the rowid, so the last row of an
/// item is read off its end.
const ITEM_INDEXES: &str = "
CREATE INDEX steps_of ON steps (item);
CREATE INDEX tickets_of ON tickets (item, kind);
";

/// Version [`V_TESTERS`] (FLOW 2.4.6 做法 r9 §7). The last row of a task in `item_testers` counts.
/// A wait's `step` was the task's last one when it began, `done` its latest done, `why` `next` or
/// `again`. A receipt's row is what AIB read of it when the report was kept: `head` the commit it
/// ran on, `host` and `os` where, `knives` how many, `bit` how many of them were caught, `out_sha`
/// the SHA-256 of what it wrote out. `receipt_rows`: what became of each receipt a seat asked
/// for of a head (`read`: what AIB read in it), and the person's words to ask once more (state
/// `again`, `run` the act's own id). A `cell_not_runs` row (`cell` its key,
/// `custom` the person's cell by it, of the done `done`) with `state` `off` takes the last one
/// back; a plan's is for the first done filed after `done` (none: the first of all), while that
/// cell is at `version`.
const TABLES_TESTERS: &str = "
CREATE TABLE item_testers (
    id     TEXT PRIMARY KEY,
    item   TEXT NOT NULL,
    seat   TEXT NOT NULL,
    active INTEGER NOT NULL CHECK (active IN (0, 1)),
    set_by TEXT NOT NULL,
    at     TEXT NOT NULL
);
CREATE INDEX item_testers_of ON item_testers (item);
CREATE INDEX item_testers_by ON item_testers (seat);
CREATE TABLE guard_seats (
    step TEXT PRIMARY KEY,
    seat TEXT NOT NULL,
    at   TEXT NOT NULL
);
CREATE TABLE tester_waits (
    id        TEXT PRIMARY KEY,
    item      TEXT NOT NULL,
    step      TEXT NOT NULL,
    done      TEXT,
    from_cell TEXT NOT NULL,
    to_cell   TEXT NOT NULL,
    seat      TEXT,
    why       TEXT NOT NULL CHECK (why IN ('next', 'again')),
    at        TEXT NOT NULL
);
CREATE INDEX tester_waits_of ON tester_waits (item);
CREATE TABLE tester_wait_ends (
    wait TEXT PRIMARY KEY,
    why  TEXT NOT NULL,
    at   TEXT NOT NULL
);
CREATE TABLE report_dones (
    report TEXT PRIMARY KEY,
    done   TEXT NOT NULL
);
CREATE TABLE cell_report_runs (
    report  TEXT PRIMARY KEY,
    run     TEXT NOT NULL,
    head    TEXT NOT NULL,
    host    TEXT NOT NULL,
    os      TEXT NOT NULL,
    passed  INTEGER NOT NULL,
    failed  INTEGER NOT NULL,
    skipped INTEGER NOT NULL,
    knives  INTEGER NOT NULL,
    bit     INTEGER NOT NULL,
    out_sha TEXT NOT NULL,
    at      TEXT NOT NULL
);
CREATE TABLE cell_not_runs (
    id     TEXT PRIMARY KEY,
    item   TEXT NOT NULL,
    cell   TEXT NOT NULL,
    custom TEXT NOT NULL,
    step   TEXT NOT NULL,
    done   TEXT NOT NULL,
    why    TEXT NOT NULL,
    by     TEXT NOT NULL,
    state  TEXT NOT NULL CHECK (state IN ('on', 'off')),
    at     TEXT NOT NULL
);
CREATE INDEX cell_not_runs_of ON cell_not_runs (item);
CREATE TABLE cell_not_run_plans (
    id      TEXT PRIMARY KEY,
    item    TEXT NOT NULL,
    cell    TEXT NOT NULL,
    custom  TEXT NOT NULL,
    version INTEGER NOT NULL,
    done    TEXT,
    why     TEXT NOT NULL,
    by      TEXT NOT NULL,
    state   TEXT NOT NULL CHECK (state IN ('on', 'off')),
    at      TEXT NOT NULL
);
CREATE INDEX cell_not_run_plans_of ON cell_not_run_plans (item);
CREATE TABLE receipt_rows (
    id    TEXT PRIMARY KEY,
    seat  TEXT NOT NULL,
    head  TEXT NOT NULL,
    run   TEXT NOT NULL,
    state TEXT NOT NULL,
    why   TEXT,
    read  TEXT,
    at    TEXT NOT NULL
);
CREATE INDEX receipt_rows_of ON receipt_rows (seat, head);
";

/// Version [`V_RUN_ASIDES`] (FLOW 2.1.5): the runs of a test the person set aside, one row a run.
const TABLES_RUN_ASIDES: &str = "
CREATE TABLE run_asides (
    id      TEXT PRIMARY KEY,
    item    TEXT NOT NULL,
    run     TEXT NOT NULL,
    command TEXT NOT NULL,
    result  TEXT NOT NULL CHECK (result IN ('red', 'unheard')),
    why     TEXT NOT NULL,
    by      TEXT NOT NULL,
    at      TEXT NOT NULL,
    UNIQUE (item, run)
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
const RULEBOOK_COLS: &[&str] = &["id", "name", "builtin", "at"];
const VERSION_COLS: &[&str] = &[
    "id",
    "rulebook",
    "version",
    "cells_json",
    "sha256",
    "by",
    "at",
    "note",
    "journaled",
];
const SETTING_COLS: &[&str] = &["id", "project", "ai_lang", "by", "at", "journaled"];
const ASSIGN_COLS: &[&str] = &[
    "id",
    "project",
    "target",
    "rulebook",
    "by",
    "at",
    "journaled",
];
const TASK_RULE_COLS: &[&str] = &["id", "item", "rules_json", "by", "at"];
const BACKFILL_COLS: &[&str] = &[
    "id",
    "project",
    "unit_kind",
    "unit",
    "cell",
    "rulebook",
    "version",
    "at",
];
const BACKFILL_STEP_COLS: &[&str] = &["step", "backfill"];
const NAME_COLS: &[&str] = &["id", "rulebook", "name", "by", "at", "journaled"];
const RB_MARK_COLS: &[&str] = &[
    "id",
    "rulebook",
    "kind",
    "moved_json",
    "by",
    "at",
    "journaled",
];
const STEP_LANG_COLS: &[&str] = &["step", "ai_lang"];
const REVIEW_CALL_COLS: &[&str] = &["unit", "cell", "round", "step", "at"];
const LOOKBACK_COLS: &[&str] = &[
    "id",
    "task",
    "run",
    "who",
    "done_pct",
    "others_now_json",
    "others_moved_json",
    "unread_ids_json",
    "adjust",
    "suggestions_json",
    "no_suggestions",
    "read_json",
    "closed_ids_json",
    "failed_ids_json",
    "status",
    "summary",
    "at",
    "journaled",
];
const QUEUE_COLS: &[&str] = &[
    "id", "kind", "lane", "host", "project", "task", "seat", "urgent", "said", "word", "wrote_by",
    "at_ms", "at",
];
const BYPASS_COLS: &[&str] = &["id", "seat", "class", "task", "at_ms", "at"];
const COORD_COLS: &[&str] = &["id", "seats", "set_by", "at"];
const CLEAN_LIST_COLS: &[&str] = &[
    "id", "seat", "root", "root_dev", "root_ino", "entries", "at_ms", "at",
];
const CLEANUP_COLS: &[&str] = &["id", "list", "seat", "name", "bytes", "result", "at"];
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

const SUMMARY_ROUND_COLS: &[&str] = &[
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
const WT_LIST_COLS: &[&str] = &[
    "id",
    "item",
    "ticket",
    "seat",
    "kind",
    "list_json",
    "sha256",
    "at",
];
const AC_MARK_COLS: &[&str] = &["id", "item", "kind", "ref", "at_ms", "at"];
const FILE_TRASH_COLS: &[&str] = &[
    "id",
    "item",
    "list",
    "seat",
    "trash_name",
    "orig_path",
    "size",
    "sha256",
    "at_ms",
    "at",
];
const BRANCH_TRASH_COLS: &[&str] = &["id", "item", "list", "seat", "branch", "sha", "at_ms", "at"];
const TRASH_END_COLS: &[&str] = &["id", "trash_row", "result", "why", "at"];

const GRAPH_LAYOUT_COLS: &[&str] = &[
    "id",
    "graph_ref",
    "version",
    "mode",
    "positions_json",
    "by",
    "at",
];
const COUNCIL_COLS: &[&str] = &[
    "id",
    "project",
    "item",
    "cell",
    "station",
    "settings_json",
    "by",
    "opened_ms",
    "opened_at",
];
const CN_MEMBER_COLS: &[&str] = &["id", "council", "member", "kind", "brand", "excluded", "at"];
const CN_ANSWER_COLS: &[&str] = &["id", "council", "member", "text", "words", "at_ms", "at"];
const CN_MARK_COLS: &[&str] = &["id", "council", "member", "kind", "by", "at_ms", "at"];
const CN_CONCLUSION_COLS: &[&str] = &["id", "council", "verdict", "body_json", "by", "at"];
const CN_COMBO_COLS: &[&str] = &["id", "name", "name_key", "members_json", "by", "at"];
const CN_SEND_COLS: &[&str] = &[
    "id",
    "council",
    "member",
    "brand",
    "text",
    "text_sha256",
    "chars",
    "est_usage",
    "ticket",
    "by",
    "at_ms",
    "at",
];
const CU_CELL_COLS: &[&str] = &["id", "by", "at"];
const CU_VERSION_COLS: &[&str] = &[
    "id",
    "cell",
    "version",
    "name_key",
    "body_json",
    "sha256",
    "by",
    "at",
];
const CU_PROPOSAL_COLS: &[&str] = &["id", "seat", "body_json", "sha256", "at_ms", "at"];
const CU_MARK_COLS: &[&str] = &["id", "proposal", "kind", "cell", "by", "at"];
const CU_STEP_COLS: &[&str] = &["step", "cell", "version"];
/// `run_modes`' columns ([`V_DRY`]).
pub(crate) const RUN_MODE_COLS: &[&str] = &["run", "mode", "at"];
/// `dry_records`' columns ([`V_DRY`]).
pub(crate) const DRY_RECORD_COLS: &[&str] =
    &["id", "run", "cell", "action", "what", "place", "size", "at"];
/// `cell_reports`' columns ([`V_REPORT`]).
pub(crate) const REPORT_COLS: &[&str] = &[
    "id", "step", "item", "cell", "version", "result", "said", "seat", "done", "at",
];
/// `seat_calls`' columns ([`V_CALLS`]).
pub(crate) const CALL_COLS: &[&str] = &[
    "id", "seat", "item", "act", "about", "step", "state", "how", "why", "at",
];
/// `seat_calls_sent`'s columns ([`V_CALLS`]).
pub(crate) const CALL_SENT_COLS: &[&str] = &["call", "at"];
/// `head_seen`'s columns ([`V_CALLS`]).
pub(crate) const HEAD_SEEN_COLS: &[&str] = &["id", "done", "head", "at"];
/// The notes' columns ([`V_NOTES`]).
pub(crate) const NOTE_COLS: &[&str] = &["id", "project", "item", "text", "by", "at"];
pub(crate) const NOTE_SENT_COLS: &[&str] = &["id", "note", "seat", "session", "at"];
pub(crate) const NOTE_ACK_COLS: &[&str] = &["note", "seat", "how", "lookback", "at"];
pub(crate) const NOTE_WAKE_COLS: &[&str] = &["id", "seat", "at"];
/// The rounds' columns ([`V_ROUNDS`]).
pub(crate) const ROUND_COLS: &[&str] = &[
    "id", "seat", "brand", "start_at", "end_at", "why", "output", "fresh", "reread", "helpers",
];
pub(crate) const ROUND_SHARE_COLS: &[&str] = &[
    "round", "item", "cell", "role", "output", "fresh", "reread", "split",
];
/// `project_folders`' columns ([`V_FOLDERS`]).
pub(crate) const FOLDER_COLS: &[&str] = &[
    "id",
    "project",
    "folder",
    "owner",
    "by",
    "at",
    "left_claims",
];
/// The testers' columns ([`V_TESTERS`]).
pub(crate) const TESTER_COLS: &[&str] = &["id", "item", "seat", "active", "set_by", "at"];
pub(crate) const GUARD_SEAT_COLS: &[&str] = &["step", "seat", "at"];
pub(crate) const TESTER_WAIT_COLS: &[&str] = &[
    "id",
    "item",
    "step",
    "done",
    "from_cell",
    "to_cell",
    "seat",
    "why",
    "at",
];
pub(crate) const WAIT_END_COLS: &[&str] = &["wait", "why", "at"];
pub(crate) const REPORT_DONE_COLS: &[&str] = &["report", "done"];
pub(crate) const REPORT_RUN_COLS: &[&str] = &[
    "report", "run", "head", "host", "os", "passed", "failed", "skipped", "knives", "bit",
    "out_sha", "at",
];
const RUN_ASIDE_COLS: &[&str] = &["id", "item", "run", "command", "result", "why", "by", "at"];
const RECEIPT_COLS: &[&str] = &["id", "seat", "head", "run", "state", "why", "read", "at"];
const NOT_RUN_COLS: &[&str] = &[
    "id", "item", "cell", "custom", "step", "done", "why", "by", "state", "at",
];
const NOT_RUN_PLAN_COLS: &[&str] = &[
    "id", "item", "cell", "custom", "version", "done", "why", "by", "state", "at",
];
const CU_GUARD_COLS: &[&str] = &[
    "step", "item", "cell", "version", "classes", "done", "by", "at",
];
/// `tool_refusals`' columns (not in [`APPEND_ONLY`]: its row of a minute counts up,
/// [`refusal_rules_sql`]).
#[cfg(test)]
pub(crate) const CU_REFUSAL_COLS: &[&str] = &[
    "id", "seat", "item", "cell", "tool", "classes", "reason", "minute", "times", "at",
];
/// The columns of a refusal that never change; `times` only goes up by one.
pub(crate) const CU_REFUSAL_FIXED: &[&str] = &[
    "id", "seat", "item", "cell", "tool", "classes", "reason", "minute", "at",
];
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

const WAIT_COLS: &[&str] = &[
    "id",
    "project",
    "item",
    "kind",
    "key",
    "content_json",
    "content_sha256",
    "step_json",
    "made_at",
    "journaled",
];

const WAIT_ANSWER_COLS: &[&str] = &[
    "id",
    "wait",
    "answer",
    "content_sha256",
    "by",
    "at",
    "journaled",
];

const USAGE_COLS: &[&str] = &["id", "project", "item", "brand", "milli", "at"];

const ROLLBACK_COLS: &[&str] = &[
    "id",
    "project",
    "item",
    "n",
    "undo_of",
    "b",
    "h",
    "c",
    "list_sha256",
    "who",
    "at",
    "journaled",
];

const ROLLBACK_END_COLS: &[&str] = &[
    "id",
    "rollback",
    "result",
    "snapshot",
    "made",
    "reason",
    "at",
    "journaled",
];

pub(crate) const APPEND_ONLY: [AppendOnly; 90] = [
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
        table: "rulebooks",
        cols: RULEBOOK_COLS,
        key: "id = NEW.id",
        since: V_RULEBOOKS,
    },
    AppendOnly {
        table: "rulebook_versions",
        cols: VERSION_COLS,
        key: "rulebook = NEW.rulebook AND version = NEW.version",
        since: V_RULEBOOKS,
    },
    AppendOnly {
        table: "dev_flow_settings",
        cols: SETTING_COLS,
        key: "id = NEW.id",
        since: V_RULEBOOKS,
    },
    AppendOnly {
        table: "rulebook_assigns",
        cols: ASSIGN_COLS,
        key: "id = NEW.id",
        since: V_RULEBOOK_OF,
    },
    AppendOnly {
        table: "task_rules",
        cols: TASK_RULE_COLS,
        key: "id = NEW.id",
        since: V_RULEBOOK_OF,
    },
    AppendOnly {
        table: "backfills",
        cols: BACKFILL_COLS,
        key: "id = NEW.id",
        since: V_RULEBOOK_OF,
    },
    AppendOnly {
        table: "backfill_steps",
        cols: BACKFILL_STEP_COLS,
        key: "step = NEW.step",
        since: V_RULEBOOK_OF,
    },
    AppendOnly {
        table: "rulebook_names",
        cols: NAME_COLS,
        key: "id = NEW.id",
        since: V_RULEBOOK_OF,
    },
    AppendOnly {
        table: "rulebook_marks",
        cols: RB_MARK_COLS,
        key: "id = NEW.id",
        since: V_RULEBOOK_OF,
    },
    AppendOnly {
        table: "step_langs",
        cols: STEP_LANG_COLS,
        key: "step = NEW.step",
        since: V_RULEBOOK_OF,
    },
    AppendOnly {
        table: "review_calls",
        cols: REVIEW_CALL_COLS,
        key: "unit = NEW.unit AND cell = NEW.cell AND round = NEW.round",
        since: V_RULEBOOK_OF,
    },
    AppendOnly {
        table: "lookbacks",
        cols: LOOKBACK_COLS,
        key: "id = NEW.id",
        since: V_LOOKBACKS,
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
        table: "queue_events",
        cols: QUEUE_COLS,
        key: "id = NEW.id",
        since: V_RESOURCE_MORE,
    },
    AppendOnly {
        table: "queue_bypass",
        cols: BYPASS_COLS,
        key: "id = NEW.id",
        since: V_RESOURCE_MORE,
    },
    AppendOnly {
        table: "coordinators",
        cols: COORD_COLS,
        key: "id = NEW.id",
        since: V_RESOURCE_MORE,
    },
    AppendOnly {
        table: "cleanup_lists",
        cols: CLEAN_LIST_COLS,
        key: "id = NEW.id",
        since: V_RESOURCE_MORE,
    },
    AppendOnly {
        table: "cleanups",
        cols: CLEANUP_COLS,
        key: "id = NEW.id",
        since: V_RESOURCE_MORE,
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
        cols: SUMMARY_ROUND_COLS,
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
    AppendOnly {
        table: "waits",
        cols: WAIT_COLS,
        key: "id = NEW.id",
        since: V_FOUR,
    },
    AppendOnly {
        table: "wait_answers",
        cols: WAIT_ANSWER_COLS,
        key: "id = NEW.id OR wait = NEW.wait",
        since: V_FOUR,
    },
    AppendOnly {
        table: "usage_counts",
        cols: USAGE_COLS,
        key: "id = NEW.id",
        since: V_FOUR,
    },
    AppendOnly {
        table: "rollbacks",
        cols: ROLLBACK_COLS,
        key: "id = NEW.id OR (item = NEW.item AND n = NEW.n)",
        since: V_FOUR,
    },
    AppendOnly {
        table: "rollback_ends",
        cols: ROLLBACK_END_COLS,
        key: "id = NEW.id OR rollback = NEW.rollback",
        since: V_FOUR,
    },
    AppendOnly {
        table: "worktree_lists",
        cols: WT_LIST_COLS,
        key: "id = NEW.id",
        since: V_CLEAN_DUE,
    },
    AppendOnly {
        table: "afterclean_marks",
        cols: AC_MARK_COLS,
        key: "id = NEW.id",
        since: V_CLEAN_DUE,
    },
    AppendOnly {
        table: "file_trash",
        cols: FILE_TRASH_COLS,
        key: "id = NEW.id OR trash_name = NEW.trash_name",
        since: V_CLEAN_DUE,
    },
    AppendOnly {
        table: "branch_trash",
        cols: BRANCH_TRASH_COLS,
        key: "id = NEW.id",
        since: V_CLEAN_DUE,
    },
    AppendOnly {
        table: "trash_ends",
        cols: TRASH_END_COLS,
        key: "id = NEW.id OR trash_row = NEW.trash_row",
        since: V_CLEAN_DUE,
    },
    AppendOnly {
        table: "graph_layouts",
        cols: GRAPH_LAYOUT_COLS,
        key: "id = NEW.id",
        since: V_GRAPH,
    },
    AppendOnly {
        table: "councils",
        cols: COUNCIL_COLS,
        key: "id = NEW.id",
        since: V_COUNCIL,
    },
    AppendOnly {
        table: "council_members",
        cols: CN_MEMBER_COLS,
        key: "id = NEW.id OR (council = NEW.council AND member = NEW.member)",
        since: V_COUNCIL,
    },
    AppendOnly {
        table: "council_answers",
        cols: CN_ANSWER_COLS,
        key: "id = NEW.id OR (council = NEW.council AND member = NEW.member)",
        since: V_COUNCIL,
    },
    AppendOnly {
        table: "council_marks",
        cols: CN_MARK_COLS,
        key: "id = NEW.id OR (council = NEW.council AND member = NEW.member AND kind = NEW.kind)",
        since: V_COUNCIL,
    },
    AppendOnly {
        table: "council_conclusions",
        cols: CN_CONCLUSION_COLS,
        key: "id = NEW.id OR council = NEW.council",
        since: V_COUNCIL,
    },
    AppendOnly {
        table: "council_combos",
        cols: CN_COMBO_COLS,
        key: "id = NEW.id OR name_key = NEW.name_key",
        since: V_COUNCIL,
    },
    AppendOnly {
        table: "council_sends",
        cols: CN_SEND_COLS,
        key: "id = NEW.id OR (council = NEW.council AND member = NEW.member)",
        since: V_COUNCIL,
    },
    AppendOnly {
        table: "custom_cells",
        cols: CU_CELL_COLS,
        key: "id = NEW.id",
        since: V_CUSTOM,
    },
    AppendOnly {
        table: "custom_cell_versions",
        cols: CU_VERSION_COLS,
        key: "id = NEW.id OR (cell = NEW.cell AND version = NEW.version)",
        since: V_CUSTOM,
    },
    AppendOnly {
        table: "custom_cell_proposals",
        cols: CU_PROPOSAL_COLS,
        key: "id = NEW.id",
        since: V_CUSTOM,
    },
    AppendOnly {
        table: "proposal_marks",
        cols: CU_MARK_COLS,
        key: "id = NEW.id OR proposal = NEW.proposal",
        since: V_CUSTOM,
    },
    AppendOnly {
        table: "step_customs",
        cols: CU_STEP_COLS,
        key: "step = NEW.step",
        since: V_CUSTOM,
    },
    AppendOnly {
        table: "guard_answers",
        cols: CU_GUARD_COLS,
        key: "step = NEW.step",
        since: V_CUSTOM,
    },
    AppendOnly {
        table: "run_modes",
        cols: RUN_MODE_COLS,
        key: "run = NEW.run",
        since: V_DRY,
    },
    AppendOnly {
        table: "dry_records",
        cols: DRY_RECORD_COLS,
        key: "id = NEW.id",
        since: V_DRY,
    },
    AppendOnly {
        table: "cell_reports",
        cols: REPORT_COLS,
        key: "id = NEW.id",
        since: V_REPORT,
    },
    AppendOnly {
        table: "seat_calls",
        cols: CALL_COLS,
        key: "id = NEW.id",
        since: V_CALLS,
    },
    AppendOnly {
        table: "seat_calls_sent",
        cols: CALL_SENT_COLS,
        key: "call = NEW.call",
        since: V_CALLS,
    },
    AppendOnly {
        table: "head_seen",
        cols: HEAD_SEEN_COLS,
        key: "id = NEW.id",
        since: V_CALLS,
    },
    AppendOnly {
        table: "notes",
        cols: NOTE_COLS,
        key: "id = NEW.id",
        since: V_NOTES,
    },
    AppendOnly {
        table: "note_sent",
        cols: NOTE_SENT_COLS,
        key: "id = NEW.id",
        since: V_NOTES,
    },
    AppendOnly {
        table: "note_acks",
        cols: NOTE_ACK_COLS,
        key: "note = NEW.note AND seat = NEW.seat",
        since: V_NOTES,
    },
    AppendOnly {
        table: "note_wakes",
        cols: NOTE_WAKE_COLS,
        key: "id = NEW.id",
        since: V_NOTES,
    },
    AppendOnly {
        table: "rounds",
        cols: ROUND_COLS,
        key: "id = NEW.id",
        since: V_ROUNDS,
    },
    AppendOnly {
        table: "round_shares",
        cols: ROUND_SHARE_COLS,
        key: "round = NEW.round AND item = NEW.item AND cell = NEW.cell AND role = NEW.role",
        since: V_ROUNDS,
    },
    AppendOnly {
        table: "project_folders",
        cols: FOLDER_COLS,
        key: "id = NEW.id",
        since: V_FOLDERS,
    },
    AppendOnly {
        table: "item_testers",
        cols: TESTER_COLS,
        key: "id = NEW.id",
        since: V_TESTERS,
    },
    AppendOnly {
        table: "guard_seats",
        cols: GUARD_SEAT_COLS,
        key: "step = NEW.step",
        since: V_TESTERS,
    },
    AppendOnly {
        table: "tester_waits",
        cols: TESTER_WAIT_COLS,
        key: "id = NEW.id",
        since: V_TESTERS,
    },
    AppendOnly {
        table: "tester_wait_ends",
        cols: WAIT_END_COLS,
        key: "wait = NEW.wait",
        since: V_TESTERS,
    },
    AppendOnly {
        table: "report_dones",
        cols: REPORT_DONE_COLS,
        key: "report = NEW.report",
        since: V_TESTERS,
    },
    AppendOnly {
        table: "cell_report_runs",
        cols: REPORT_RUN_COLS,
        key: "report = NEW.report",
        since: V_TESTERS,
    },
    AppendOnly {
        table: "cell_not_runs",
        cols: NOT_RUN_COLS,
        key: "id = NEW.id",
        since: V_TESTERS,
    },
    AppendOnly {
        table: "cell_not_run_plans",
        cols: NOT_RUN_PLAN_COLS,
        key: "id = NEW.id",
        since: V_TESTERS,
    },
    AppendOnly {
        table: "receipt_rows",
        cols: RECEIPT_COLS,
        key: "id = NEW.id",
        since: V_TESTERS,
    },
    AppendOnly {
        table: "run_asides",
        cols: RUN_ASIDE_COLS,
        key: "id = NEW.id OR (item = NEW.item AND run = NEW.run)",
        since: V_RUN_ASIDES,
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

/// `tool_refusals` (FLOW 2.4, afb95 r4 N1): a row changes only by its `times` going up by one,
/// every other column the same; none is deleted; a second row of a seat, tool, reason and minute
/// is refused.
fn refusal_rules_sql() -> String {
    let fixed = same_cols(CU_REFUSAL_FIXED);
    let mut sql = raise_on(
        "tool_refusals_no_update",
        "UPDATE",
        "tool_refusals",
        &format!("WHEN NOT (NEW.times = OLD.times + 1 AND {fixed})"),
    );
    sql.push_str(&raise_on(
        "tool_refusals_no_delete",
        "DELETE",
        "tool_refusals",
        "",
    ));
    sql.push_str(&reuse_trigger(
        "tool_refusals",
        "id = NEW.id OR (seat = NEW.seat AND tool = NEW.tool AND reason = NEW.reason \
         AND minute = NEW.minute)",
    ));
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
    if from < V_RULEBOOKS {
        tx.execute_batch(TABLES_V7)?;
        triggers_of(tx, V_RULEBOOKS)?;
        builtin_rulebooks(tx)?;
    }
    if from < V_RULEBOOK_OF {
        tx.execute_batch(TABLES_V8)?;
        triggers_of(tx, V_RULEBOOK_OF)?;
        builtin_more(tx)?;
    }
    if from < V_LOOKBACKS {
        lookbacks_step(tx)?;
    }
    // FLOW 4.1: its own step, after 7 to 9 (a file below 9 gets those first)
    if from < V_DRAFTS {
        tx.execute_batch(TABLES_DRAFTS)?;
        triggers_of(tx, V_DRAFTS)?;
    }
    // FLOW 乙段 3.4 其餘: its own step, after 7 to 10
    if from < V_RESOURCE_MORE {
        tx.execute_batch(TABLES_V11)?;
        triggers_of(tx, V_RESOURCE_MORE)?;
    }
    // FLOW 3.3.5: its own step, after 7 to 11
    if from < V_PROPOSALS {
        tx.execute_batch(TABLES_V12)?;
        triggers_of(tx, V_PROPOSALS)?;
    }
    // FLOW 5.1.1-5.1.3: its own step, only CREATE TABLE (3.3 r3), after 7 to 12
    if from < V_SPLIT {
        tx.execute_batch(TABLES_SPLIT)?;
        triggers_of(tx, V_SPLIT)?;
    }
    // FLOW 5.2: its own step, only CREATE TABLE (3.3 r3), after 7 to 13
    if from < V_SUMMARY {
        tx.execute_batch(TABLES_SUMMARY)?;
        triggers_of(tx, V_SUMMARY)?;
    }
    // FLOW 6.2: its own step, only CREATE TABLE (3.3 r3), after 7 to 14
    if from < V_FOUR {
        tx.execute_batch(TABLES_FOUR)?;
        triggers_of(tx, V_FOUR)?;
    }
    // FLOW 乙段 6.3: its own step, only CREATE TABLE (3.3 r3), after 7 to 15
    if from < V_CLEAN_DUE {
        tx.execute_batch(TABLES_CLEAN_DUE)?;
        triggers_of(tx, V_CLEAN_DUE)?;
    }
    // FLOW 2.3: its own step, only CREATE TABLE (3.3 r3), after 7 to 16
    if from < V_GRAPH {
        tx.execute_batch(TABLES_GRAPH)?;
        triggers_of(tx, V_GRAPH)?;
    }
    // FLOW 乙段 2.5: its own step, only CREATE TABLE (3.3 r3), after 7 to 17
    if from < V_COUNCIL {
        tx.execute_batch(TABLES_COUNCIL)?;
        triggers_of(tx, V_COUNCIL)?;
    }
    // FLOW 2.4: its own step, only CREATE TABLE (3.3 r3), after 7 to 18
    if from < V_CUSTOM {
        tx.execute_batch(TABLES_CUSTOM)?;
        triggers_of(tx, V_CUSTOM)?;
        tx.execute_batch(&refusal_rules_sql())?;
    }
    // FLOW 2.6: its own step, CREATE TABLE and the modes of the tasks started before it, after 7
    // to 19 (r2 L1: no running task is left with no mode)
    if from < V_DRY {
        tx.execute_batch(TABLES_DRY)?;
        tx.execute_batch(dry::RUN_MODES_BEFORE)?;
        triggers_of(tx, V_DRY)?;
    }
    // FLOW 2.4.4: its own step, only CREATE TABLE (3.3 r3), after 7 to 20
    if from < V_REPORT {
        tx.execute_batch(TABLES_REPORT)?;
        triggers_of(tx, V_REPORT)?;
    }
    // FLOW 2.4.5 B: its own step, only CREATE TABLE (3.3 r3), after 7 to 21
    if from < V_CALLS {
        tx.execute_batch(TABLES_CALLS)?;
        triggers_of(tx, V_CALLS)?;
    }
    // FLOW 3.3.3: its own step, only CREATE TABLE (3.3 r3), after 7 to 22
    if from < V_NOTES {
        tx.execute_batch(TABLES_NOTES)?;
        triggers_of(tx, V_NOTES)?;
    }
    // FLOW 3.3.4: its own step, only CREATE TABLE (3.3 r3), after 7 to 23
    if from < V_ROUNDS {
        tx.execute_batch(TABLES_ROUNDS)?;
        triggers_of(tx, V_ROUNDS)?;
    }
    // FLOW 2.4.5 B: its own step, only CREATE TABLE, after 7 to 24
    if from < V_FOLDERS {
        tx.execute_batch(TABLES_FOLDERS)?;
        triggers_of(tx, V_FOLDERS)?;
    }
    // FLOW 3.3.10: its own step, only CREATE INDEX, after 7 to 25
    if from < V_ITEM_INDEXES {
        tx.execute_batch(ITEM_INDEXES)?;
    }
    // FLOW 2.4.6: its own step, only CREATE TABLE, after 7 to 26
    if from < V_TESTERS {
        tx.execute_batch(TABLES_TESTERS)?;
        triggers_of(tx, V_TESTERS)?;
    }
    // FLOW 2.1.5: its own step, only CREATE TABLE, after 7 to 27
    if from < V_RUN_ASIDES {
        tx.execute_batch(TABLES_RUN_ASIDES)?;
        triggers_of(tx, V_RUN_ASIDES)?;
    }
    Ok(())
}

/// Version 8's rows: 快速通道 and 嚴格 and their version 1, from [`BUILTIN_FAST`] and
/// [`BUILTIN_STRICT`] (18992 N1), in the step's own transaction; no event (`journaled` 1).
fn builtin_more(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let at: String = tx.query_row(NOW_SQL, [], |r| r.get(0))?;
    let more = [
        (RULEBOOK_FAST, FAST_NAME_KEY, BUILTIN_FAST),
        (RULEBOOK_STRICT, STRICT_NAME_KEY, BUILTIN_STRICT),
    ];
    for (id, name, table) in more {
        tx.execute(
            "INSERT INTO rulebooks (id, name, builtin, at) VALUES (?1, ?2, 1, ?3)",
            params![id, name, at],
        )?;
        let first = version_row(id, 1, builtin_json(table), BUILTIN_BY, &at, NOTE_BUILTIN);
        insert_version(tx, &first, true)?;
    }
    Ok(())
}

/// Version 7's rows: 一般開發 and its version 1, from [`BUILTIN_GENERAL`] (18992 N1), in the
/// step's own transaction. No event: nobody changed anything (`journaled` 1).
fn builtin_rulebooks(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let at: String = tx.query_row(NOW_SQL, [], |r| r.get(0))?;
    tx.execute(
        "INSERT INTO rulebooks (id, name, builtin, at) VALUES (?1, ?2, 1, ?3)",
        params![RULEBOOK_GENERAL, GENERAL_NAME_KEY, at],
    )?;
    let first_cells = builtin_json(BUILTIN_GENERAL);
    let first = version_row(
        RULEBOOK_GENERAL,
        1,
        first_cells,
        BUILTIN_BY,
        &at,
        NOTE_BUILTIN,
    );
    insert_version(tx, &first, true)?;
    Ok(())
}

/// [`V_LOOKBACKS`] (FLOW 3.2.3): the `lookbacks` table and its three triggers, nothing else.
fn lookbacks_step(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(TABLES_V9)?;
    triggers_of(tx, V_LOOKBACKS)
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
    /// A new version of a rulebook (version 7): `dev_flow.rulebook.changed`.
    RulebookVersions,
    /// A project's ai_lang set (version 7): `dev_flow.ai_lang.changed`.
    Settings,
    /// A rulebook named for a project or an item (version 8): `dev_flow.rulebook.assigned`.
    Assigns,
    /// A rulebook's name (version 8): `dev_flow.rulebook.list_changed`.
    Names,
    /// A rulebook deleted or undeleted (version 8): `dev_flow.rulebook.list_changed`.
    Marks,
    /// A seat's 回頭看單 (version 9, [`V_LOOKBACKS`]).
    Lookbacks,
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
    /// A question in the list 等你 (version [`V_FOUR`]): ids and its kind only.
    Waits,
    /// An answer to one (version [`V_FOUR`]).
    WaitAnswers,
    /// A 一鍵退回 begun (version [`V_FOUR`]).
    Rollbacks,
    /// How it ended (version [`V_FOUR`]).
    RollbackEnds,
}

impl FlowTable {
    pub const ALL: [FlowTable; 22] = [
        FlowTable::Projects,
        FlowTable::Tickets,
        FlowTable::Steps,
        FlowTable::SendBacks,
        FlowTable::RulebookVersions,
        FlowTable::Settings,
        FlowTable::Assigns,
        FlowTable::Names,
        FlowTable::Marks,
        FlowTable::Lookbacks,
        FlowTable::Drafts,
        FlowTable::DraftLocks,
        FlowTable::PointPuts,
        FlowTable::Breakdowns,
        FlowTable::SummaryRounds,
        FlowTable::SummaryFindings,
        FlowTable::Summaries,
        FlowTable::TeamPlans,
        FlowTable::Waits,
        FlowTable::WaitAnswers,
        FlowTable::Rollbacks,
        FlowTable::RollbackEnds,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FlowTable::Projects => "projects",
            FlowTable::Tickets => "tickets",
            FlowTable::Steps => "steps",
            FlowTable::SendBacks => "item_sendbacks",
            FlowTable::RulebookVersions => "rulebook_versions",
            FlowTable::Settings => "dev_flow_settings",
            FlowTable::Assigns => "rulebook_assigns",
            FlowTable::Names => "rulebook_names",
            FlowTable::Marks => "rulebook_marks",
            FlowTable::Lookbacks => "lookbacks",
            FlowTable::Drafts => "drafts",
            FlowTable::DraftLocks => "draft_locks",
            FlowTable::PointPuts => "point_puts",
            FlowTable::Breakdowns => "breakdowns",
            FlowTable::SummaryRounds => "summary_rounds",
            FlowTable::SummaryFindings => "summary_findings",
            FlowTable::Summaries => "summaries",
            FlowTable::TeamPlans => "team_plans",
            FlowTable::Waits => "waits",
            FlowTable::WaitAnswers => "wait_answers",
            FlowTable::Rollbacks => "rollbacks",
            FlowTable::RollbackEnds => "rollback_ends",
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

/// A project and its items, read at one moment: by level, then parent, then place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    pub project: ProjectRow,
    pub items: Vec<ItemRow>,
    /// The projects broken down, for [`layers::Layers`].
    pub broken: layers::Broken,
    /// The 先不做 of each item put aside itself by a row of `defers` (its last one).
    pub defers: Vec<DeferRow>,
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

/// A 回頭看 sheet's status: every letter closed, or some not (the fifth cell is not passed).
pub const LOOKBACK_OK: &str = "ok";
pub const LOOKBACK_PARTIAL: &str = "partial";

/// One row of `lookbacks` (version 7, FLOW 3.2.3): a 回頭看單 as aibd took it. The `*_json`
/// fields are JSON text as aibd wrote them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookbackRow {
    pub id: String,
    pub task: String,
    pub run: String,
    pub who: String,
    pub done_pct: i64,
    pub others_now_json: String,
    pub others_moved_json: String,
    pub unread_ids_json: String,
    pub adjust: String,
    pub suggestions_json: String,
    pub no_suggestions: bool,
    pub read_json: String,
    pub closed_ids_json: String,
    pub failed_ids_json: String,
    /// [`LOOKBACK_OK`] or [`LOOKBACK_PARTIAL`].
    pub status: String,
    pub summary: String,
    pub at: String,
}

/// One row of `queue_events` (version [`V_RESOURCE_MORE`]): what happened to a queue. `kind`
/// is one of the `Q_*` words; `lane` build or merge; `host` the machine (build) or the machine
/// the merge builds on; `seat` the seat it is about; `wrote_by` the seat, the page or aibd.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueRow {
    pub id: String,
    pub kind: String,
    pub lane: String,
    pub host: String,
    pub project: String,
    pub task: String,
    pub seat: String,
    pub urgent: bool,
    pub said: Option<String>,
    pub word: Option<String>,
    pub wrote_by: String,
    pub at_ms: i64,
    pub at: String,
}

/// A seat took its place in a queue.
pub const Q_JOIN: &str = "join";
/// A seat left its place (or gave it up when asked to stop).
pub const Q_LEAVE: &str = "leave";
/// aibd let the place of a seat that stopped go (席停了，放掉位置).
pub const Q_RELEASE: &str = "release";
/// A task was marked urgent (the page or a coordinator seat).
pub const Q_URGENT: &str = "urgent";
/// aibd asked the seat holding the place to stop at its next stopping point.
pub const Q_STOP_ASKED: &str = "stop_asked";
/// aibd gave a waiting seat its turn.
pub const Q_TURN: &str = "turn";
/// A seat waited 30 minutes: the person was asked.
pub const Q_ASKED: &str = "asked";
/// The person answered that ask (`word`).
pub const Q_ANSWERED: &str = "answered";
/// aibd: a turn held long with someone waiting, told to the coordinators (3.4.5). Its id is
/// the turn's own, so a turn has one at most.
pub const Q_HELD_LONG: &str = "held_long";
/// The page or a coordinator seat let a turn held long go: its place goes (3.4.5).
pub const Q_LET_GO: &str = "let_go";

/// What a let_go reads (3.4.5, afb95 r1 N2): the coordinator list in force, the row `held`
/// names, every queue event and the last one's id, all read in the transaction that writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LetGoSeen {
    pub coordinators: Vec<String>,
    pub held: Option<QueueRow>,
    pub rows: Vec<QueueRow>,
    pub last: Option<String>,
}

/// What a let_go's check says: the row to write (and what else the caller keeps), or the code
/// of its refusal.
pub type LetGoOut<T> = std::result::Result<(QueueRow, T), &'static str>;

/// One row of `queue_bypass`: a build command of class `class` heard from `seat`, which held no
/// build place. No text of the command is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BypassRow {
    pub id: String,
    pub seat: String,
    pub class: String,
    pub task: Option<String>,
    pub at_ms: i64,
    pub at: String,
}

/// One row of `cleanup_lists`: what aibd listed as safe to clean under one seat's folder `root`,
/// with the folder's device and inode as it was opened then; `entries` is aibd's own JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanListRow {
    pub id: String,
    pub seat: String,
    pub root: String,
    pub root_dev: String,
    pub root_ino: String,
    pub entries: String,
    pub at_ms: i64,
    pub at: String,
}

/// One row of `cleanups`: one entry of a list, deleted or left (`result`), and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupRow {
    pub id: String,
    pub list: String,
    pub seat: String,
    pub name: String,
    pub bytes: i64,
    pub result: String,
    pub at: String,
}

/// One row of `worktree_lists` ([`V_CLEAN_DUE`]): a seat's copy listed at a claim or a done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeListRow {
    pub id: String,
    pub item: String,
    pub ticket: String,
    pub seat: String,
    pub kind: String,
    pub list_json: String,
    pub sha256: String,
    pub at: String,
}

/// One row of `afterclean_marks` ([`V_CLEAN_DUE`]): `merged`, `listed` or `confirmed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AfterMarkRow {
    pub id: String,
    pub item: String,
    pub kind: String,
    pub r#ref: String,
    pub at_ms: i64,
    pub at: String,
}

/// One row of `file_trash` ([`V_CLEAN_DUE`]): a file moved into AIB's trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTrashRow {
    pub id: String,
    pub item: String,
    pub list: String,
    pub seat: String,
    pub trash_name: String,
    pub orig_path: String,
    pub size: i64,
    pub sha256: String,
    pub at_ms: i64,
    pub at: String,
}

/// One row of `branch_trash` ([`V_CLEAN_DUE`]): a copy's branch waiting to be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchTrashRow {
    pub id: String,
    pub item: String,
    pub list: String,
    pub seat: String,
    pub branch: String,
    pub sha: String,
    pub at_ms: i64,
    pub at: String,
}

/// One row of `trash_ends` ([`V_CLEAN_DUE`]): how a trash row ended, once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashEndRow {
    pub id: String,
    pub row: String,
    pub result: String,
    pub why: Option<String>,
    pub at: String,
}

/// What one confirm of an after-merge list writes, in one transaction: the files moved, the
/// branches waiting, the cleanup log's rows and the item's `confirmed` mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AfterConfirm {
    pub files: Vec<FileTrashRow>,
    pub branches: Vec<BranchTrashRow>,
    pub cleanups: Vec<CleanupRow>,
    pub mark: AfterMarkRow,
}

// ---- FLOW 乙段 2.5: 遇事不決, a council (version V_COUNCIL) ----

/// A member's kinds.
pub const MEMBER_SEAT: &str = "seat";
pub const MEMBER_EXTERNAL: &str = "external";
/// Why a member was left out: it is the item's author (R8, 做法 r3 §1).
pub const EXCLUDED_AUTHOR: &str = "author";
/// A mark's kinds (做法 r3 §2; 18992 r1 L1: `summarizer_called` keeps when the summary's
/// deadline counts from).
pub const CN_TIMED_OUT: &str = "timed_out";
pub const CN_NOT_SENT: &str = "not_sent";
pub const CN_TOO_FEW: &str = "too_few";
pub const CN_SUMMARIZER_CALLED: &str = "summarizer_called";
pub const CN_SUMMARIZER_FAILED: &str = "summarizer_failed";
/// The conclusion followed with no review (`you_review` off).
pub const CN_WENT: &str = "went";
pub const CN_YOU_OK: &str = "you_ok";
pub const CN_YOU_BACK: &str = "you_back";
/// The marks after which a council is over: nothing more is written to it.
pub const CN_ENDS: [&str; 5] = [
    CN_TOO_FEW,
    CN_SUMMARIZER_FAILED,
    CN_WENT,
    CN_YOU_OK,
    CN_YOU_BACK,
];

/// One row of `councils` ([`V_COUNCIL`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CouncilRow {
    pub id: String,
    pub project: String,
    pub item: String,
    pub cell: Option<String>,
    pub station: Option<String>,
    pub settings_json: String,
    pub by: String,
    pub opened_ms: i64,
    pub opened_at: String,
}

/// One row of `council_members` ([`V_COUNCIL`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CouncilMemberRow {
    pub id: String,
    pub council: String,
    pub member: String,
    pub kind: String,
    pub brand: String,
    pub excluded: Option<String>,
    pub at: String,
}

/// One row of `council_answers` ([`V_COUNCIL`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CouncilAnswerRow {
    pub id: String,
    pub council: String,
    pub member: String,
    pub text: String,
    pub words: i64,
    pub at_ms: i64,
    pub at: String,
}

/// One row of `council_marks` ([`V_COUNCIL`]); `member` empty for the whole council.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CouncilMarkRow {
    pub id: String,
    pub council: String,
    pub member: String,
    pub kind: String,
    pub by: String,
    pub at_ms: i64,
    pub at: String,
}

/// One row of `council_conclusions` ([`V_COUNCIL`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CouncilConclusionRow {
    pub id: String,
    pub council: String,
    pub verdict: String,
    pub body_json: String,
    pub by: String,
    pub at: String,
}

/// One row of `council_combos` ([`V_COUNCIL`]); `name_key` is the name as 2.2 compares names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CouncilComboRow {
    pub id: String,
    pub name: String,
    pub name_key: String,
    pub members_json: String,
    pub by: String,
    pub at: String,
}

/// One row of `council_sends` ([`V_COUNCIL`]): the whole text written to an outside seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CouncilSendRow {
    pub id: String,
    pub council: String,
    pub member: String,
    pub brand: String,
    pub text: String,
    pub text_sha256: String,
    pub chars: i64,
    pub est_usage: i64,
    pub ticket: String,
    pub by: String,
    pub at_ms: i64,
    pub at: String,
}

/// Every row of one council, as one read or one transaction saw them, each list in the order
/// written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CouncilRows {
    pub council: CouncilRow,
    pub members: Vec<CouncilMemberRow>,
    pub answers: Vec<CouncilAnswerRow>,
    pub marks: Vec<CouncilMarkRow>,
    pub conclusion: Option<CouncilConclusionRow>,
    pub sends: Vec<CouncilSendRow>,
}

impl CouncilRows {
    /// The mark of `kind` on `member` (empty: the council's own), if written.
    pub fn mark(&self, member: &str, kind: &str) -> Option<&CouncilMarkRow> {
        self.marks
            .iter()
            .find(|m| m.member == member && m.kind == kind)
    }

    /// The council is over: one of [`CN_ENDS`] is written.
    pub fn ended(&self) -> bool {
        self.marks
            .iter()
            .any(|m| m.member.is_empty() && CN_ENDS.contains(&m.kind.as_str()))
    }

    /// `member`'s answer, if it answered.
    pub fn answer(&self, member: &str) -> Option<&CouncilAnswerRow> {
        self.answers.iter().find(|a| a.member == member)
    }

    /// What was sent to the outside `member`, if it was.
    pub fn send(&self, member: &str) -> Option<&CouncilSendRow> {
        self.sends.iter().find(|s| s.member == member)
    }
}

/// What one [`FlowDb::council_apply`] writes, in one transaction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CouncilWrite {
    pub answers: Vec<CouncilAnswerRow>,
    pub marks: Vec<CouncilMarkRow>,
    pub conclusion: Option<CouncilConclusionRow>,
    pub sends: Vec<CouncilSendRow>,
}

impl CouncilWrite {
    /// Nothing to write.
    pub fn is_empty(&self) -> bool {
        self.answers.is_empty()
            && self.marks.is_empty()
            && self.conclusion.is_none()
            && self.sends.is_empty()
    }
}

/// What [`FlowDb::council_apply`] came to: the rows after the write, or the code the decision
/// refused with (nothing written).
pub type CouncilApplied = std::result::Result<CouncilRows, &'static str>;

/// [`FlowDb::council_apply`]'s refusal when there is no such council.
pub const COUNCIL_MISSING: &str = "council_not_found";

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
    /// The ai_lang the step's words were made in (version 8, `step_langs`).
    pub lang: Option<String>,
    /// Into the person's own cell: the id of the cell's version the step's words are, empty when
    /// it could not be read. Not its latest in the write's transaction: nothing is written
    /// (afb95 2.4.4 碼 L1). `None`: the step gives no words of a cell.
    pub own: Option<String>,
    /// The 補審 this step walks (version 8, `backfill_steps`; 18992 L2).
    pub backfill: Option<String>,
    /// What the move was decided on about the rest of its small item (18992 L1).
    pub gate: Option<UnitGate>,
    /// The done this step is to have tested, from the first cell after 交完成單 on (2.4.6): a
    /// hand-in's own step, also one made late. `None`: any other move.
    pub tested: Option<String>,
    /// The cells it goes past, or leaves with no report, by the person's word alone (2.4.6 §5):
    /// their keys. One of them run after all by then: nothing is written.
    pub over: Vec<String>,
}

/// What a move was decided on (FLOW 2.2, 18992 L1, 18992 2.2 r1 L1): every other task of its
/// small item and the id of its last step as aibd read it (none: no step yet), read again in
/// the write's own transaction; one moved since, nothing is written ([`FlowRefused::StepMoved`]:
/// the ticket is filed again on what is there now). No key is read as a kind here: keys are a
/// rulebook's own. `call`: the small item's review sent with this move, refused when that round
/// was sent already (`review_calls`' primary key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitGate {
    pub others: Vec<(String, Option<String>)>,
    pub call: Option<ReviewCall>,
}

/// One small item's review sent (version 8): `round` names the done tickets it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewCall {
    pub unit: String,
    pub cell: String,
    pub round: String,
    pub step: String,
    pub at: String,
}

/// What a ticket brings with it into its transaction (each may be none): a claim's disk space
/// in bytes, AIB's own checks, the step it moves, and the wait of 等你 that holds its move.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketExtra {
    /// The step the ticket was read at and does not move (2.4.4 §4: a done filed again inside
    /// the person's own cell): the task's last step still, else [`FlowRefused::StepMoved`].
    pub still: Option<String>,
    pub need: Option<i64>,
    pub check: Option<NewCheck>,
    pub step: Option<StepWrite>,
    /// FLOW 6.2.1 / 6.2.3 (R10): the wait that holds the move, put as [`FlowDb::put_wait`] puts
    /// it but in the ticket's transaction, so a ticket not filed leaves no wait behind.
    pub wait: Option<WaitRow>,
    /// What a review ticket reviews (2.2: the cell the task is in says).
    pub review: ReviewOf,
    /// 2.4.5 §2b (afb95 M1): the claim or done the reviewer read. Not the latest one in the
    /// ticket's transaction: [`FlowRefused::TicketChanged`], nothing written.
    pub about: Option<String>,
    /// 2.4.5 B (afb95 0701e3ec3 L2): the row of the project's folder (none: none was kept) when
    /// the writer's copy was asked about. Another one since: [`FlowRefused::StepMoved`], nothing
    /// written. None: not asked.
    pub folder: Option<Option<String>>,
}

/// What a review ticket reviews (FLOW 2.2 §2): a done by another seat (審成果, the default),
/// the claim's plan before any done (審做法: no done needed), or the writer's own done (自查:
/// the writer files it).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReviewOf {
    #[default]
    Done,
    Plan,
    SelfCheck,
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
    /// A review that names a ticket (2.4.5 §2b) another has been filed after: the latest now.
    TicketChanged(String),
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
    /// No such rulebook (or it has no version).
    RulebookMissing,
    /// `base_version` is not the rulebook's latest (`revision_mismatch`): the latest now.
    RulebookStale(i64),
    /// 取消還原 when the latest version is not a 還原預設.
    NothingToUndo,
    /// A refusal the caller worked out on what the transaction read (FLOW 2.2: a 補審 count
    /// that changed, a name taken, a rulebook in use …): its status and body as JSON text, and
    /// whether it is kept under the request's key.
    Answer {
        status: u16,
        body: String,
        keep: bool,
    },
    /// A task proposed under a small item the person already accepted (3.3.5: back to the
    /// discussion to add more).
    ItemDone,
    /// A proposal under an item that is not a small item ([`layers::Layer::Minor`]).
    NotSmallItem,
    /// A claim on an item of a broken-down tree that is no task and has none (3.3.6).
    EmptySmallItem,
    /// No such proposal.
    ProposalMissing,
    /// A proposal accepted (or estimated, or changed) after it became an item.
    AlreadyAccepted,
    /// A proposal accepted with no estimate of the words it has now.
    NotEstimated,
    /// 對 on a done ticket the person sent back with 不對 already (18992 31t r1 N3): the writer's
    /// next done is the one to accept.
    DoneSentBack,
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
    /// The breaker changed since aibd checked it (afb95 REVIEW ef01b0ff7 L1).
    BreakerChanged,
    /// The draft a breakdown is of is no longer the latest confirmed one (afb95 L1).
    DraftChanged,
    /// FLOW 5.2.1: a round of the summary runs in the project already (`summary_running`).
    SummaryRunning,
    /// No such summary.
    SummaryMissing,
    /// FLOW 6.2.2: a rollback of the project runs (`rollback_running`): no ticket, no merge
    /// back, no seat named, no other rollback until it ends.
    RollbackRunning,
    /// The item has [`ROLLBACK_N_MAX`] rollbacks already.
    RollbackFull,
    /// FLOW 6.2.4: no such wait.
    WaitMissing,
    /// The wait was asked again with other words, or its words are not the ones answered
    /// (`wait_changed`): the latest is read and asked again.
    WaitChanged,
    /// The wait has its answer already.
    WaitAnswered,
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

// ---- version 7: rulebooks (FLOW 2.1) ----

/// The built-in rulebook 一般開發's id (the projects' `ruleset` until 2.2 names others).
pub const RULEBOOK_GENERAL: &str = "builtin:general";
/// 一般開發's name, a word key (the page and GLOSSARY have its four languages, R22).
pub const GENERAL_NAME_KEY: &str = "ui.devflow.rulebook.general";
/// Who wrote a built-in version.
pub const BUILTIN_BY: &str = "aib";
/// What made a version: built in, a change, 還原預設, 取消還原.
pub const NOTE_BUILTIN: &str = "builtin";
pub const NOTE_EDIT: &str = "edit";
pub const NOTE_RESTORE: &str = "restore_default";
pub const NOTE_UNDO: &str = "undo_restore";

/// A line of a cell: a built-in sentence by its word key (it follows the AI's language), or
/// the person's own words as typed (18992 / aeb5c r1 M1: never both, never neither).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Key(String),
    Text(String),
}

/// Where a rule holds: this cell only, or every cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    This,
    Every,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::This => "this",
            Scope::Every => "every",
        }
    }

    pub fn parse(word: &str) -> Option<Scope> {
        match word {
            "this" => Some(Scope::This),
            "every" => Some(Scope::Every),
            _ => None,
        }
    }
}

/// A rule of a cell and where it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub line: Line,
    pub scope: Scope,
}

/// One cell of a rulebook: its key (a fixed cell's is its kind), its kind, what to do and the
/// rules to keep, and (FLOW 2.3) its settings and its exits, none for a cell that has none.
/// Whether it is fixed is its kind's (`aib_core::graph::CATALOG`), never kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub key: String,
    pub kind: String,
    pub todo: Vec<Line>,
    pub rules: Vec<Rule>,
    pub settings: Vec<(String, Setting)>,
    pub exits: Exits,
}

impl Cell {
    /// The cell as the graph's checks, layout and paint read it.
    pub fn node(&self) -> Node<'_> {
        Node {
            key: &self.key,
            kind: &self.kind,
            settings: &self.settings,
            exits: &self.exits,
        }
    }
}

/// A built-in cell as the program holds it: its kind (its key too) and word keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinCell {
    pub kind: &'static str,
    pub todo: &'static [&'static str],
    pub rules: &'static [&'static str],
}

/// 一般開發 as spec r27 10.1 has it (Andy 12-11: 審做法 and 審成果(另一個 AI), no 自查), each
/// sentence a word key, each rule for its own cell. Version 1 is written from this.
pub const BUILTIN_GENERAL: &[BuiltinCell] = &[
    BuiltinCell {
        kind: "claim",
        todo: &[
            "ui.devflow.rule.claim.todo1",
            "ui.devflow.rule.claim.todo2",
            "ui.devflow.rule.claim.todo3",
        ],
        rules: &["ui.devflow.rule.claim.rule1"],
    },
    BuiltinCell {
        kind: "plan",
        todo: &["ui.devflow.rule.plan.todo1", "ui.devflow.rule.plan.todo2"],
        rules: &["ui.devflow.rule.plan.rule1"],
    },
    BuiltinCell {
        kind: "review_plan",
        todo: &[
            "ui.devflow.rule.review_plan.todo1",
            "ui.devflow.rule.review_plan.todo2",
        ],
        rules: &["ui.devflow.rule.review_plan.rule1"],
    },
    BuiltinCell {
        kind: "code",
        todo: &["ui.devflow.rule.code.todo1"],
        rules: &["ui.devflow.rule.code.rule1", "ui.devflow.rule.code.rule2"],
    },
    BuiltinCell {
        kind: "hand_in",
        todo: &["ui.devflow.rule.hand_in.todo1"],
        rules: &["ui.devflow.rule.hand_in.rule1"],
    },
    BuiltinCell {
        kind: "review_other",
        todo: &["ui.devflow.rule.review_other.todo1"],
        rules: &["ui.devflow.rule.review_other.rule1"],
    },
    BuiltinCell {
        kind: "lookback",
        todo: &[
            "ui.devflow.rule.lookback.todo1",
            "ui.devflow.rule.lookback.todo2",
            "ui.devflow.rule.lookback.todo3",
        ],
        rules: &["ui.devflow.rule.lookback.rule1"],
    },
];

/// 快速通道's and 嚴格's ids and names (word keys, FLOW 2.2 §4).
pub const RULEBOOK_FAST: &str = "builtin:fast";
pub const RULEBOOK_STRICT: &str = "builtin:strict";
pub const FAST_NAME_KEY: &str = "ui.devflow.rulebook.fast";
pub const STRICT_NAME_KEY: &str = "ui.devflow.rulebook.strict";
/// The three built-in rulebooks: kept, never deleted (2.2 §4 `builtin_kept`).
pub const BUILTINS: [&str; 3] = [RULEBOOK_GENERAL, RULEBOOK_FAST, RULEBOOK_STRICT];

const CLAIM_CELL: BuiltinCell = BuiltinCell {
    kind: "claim",
    todo: &[
        "ui.devflow.rule.claim.todo1",
        "ui.devflow.rule.claim.todo2",
        "ui.devflow.rule.claim.todo3",
    ],
    rules: &["ui.devflow.rule.claim.rule1"],
};
const PLAN_CELL: BuiltinCell = BuiltinCell {
    kind: "plan",
    todo: &["ui.devflow.rule.plan.todo1", "ui.devflow.rule.plan.todo2"],
    rules: &["ui.devflow.rule.plan.rule1"],
};
const REVIEW_PLAN_CELL: BuiltinCell = BuiltinCell {
    kind: "review_plan",
    todo: &[
        "ui.devflow.rule.review_plan.todo1",
        "ui.devflow.rule.review_plan.todo2",
    ],
    rules: &["ui.devflow.rule.review_plan.rule1"],
};
const CODE_CELL: BuiltinCell = BuiltinCell {
    kind: "code",
    todo: &["ui.devflow.rule.code.todo1"],
    rules: &["ui.devflow.rule.code.rule1", "ui.devflow.rule.code.rule2"],
};
const HAND_IN_CELL: BuiltinCell = BuiltinCell {
    kind: "hand_in",
    todo: &["ui.devflow.rule.hand_in.todo1"],
    rules: &["ui.devflow.rule.hand_in.rule1"],
};
const REVIEW_SELF_CELL: BuiltinCell = BuiltinCell {
    kind: "review_self",
    todo: &["ui.devflow.rule.review_self.todo1"],
    rules: &["ui.devflow.rule.review_self.rule1"],
};
const REVIEW_OTHER_CELL: BuiltinCell = BuiltinCell {
    kind: "review_other",
    todo: &["ui.devflow.rule.review_other.todo1"],
    rules: &["ui.devflow.rule.review_other.rule1"],
};
const REVIEW_PERSON_CELL: BuiltinCell = BuiltinCell {
    kind: "review_person",
    todo: &["ui.devflow.rule.review_person.todo1"],
    rules: &[],
};
const LOOKBACK_CELL: BuiltinCell = BuiltinCell {
    kind: "lookback",
    todo: &[
        "ui.devflow.rule.lookback.todo1",
        "ui.devflow.rule.lookback.todo2",
        "ui.devflow.rule.lookback.todo3",
    ],
    rules: &["ui.devflow.rule.lookback.rule1"],
};

/// 快速通道 (2.2 §4): the five fixed cells and 審成果(另一個 AI) after 交完成單.
pub const BUILTIN_FAST: &[BuiltinCell] = &[
    CLAIM_CELL,
    PLAN_CELL,
    CODE_CELL,
    HAND_IN_CELL,
    REVIEW_OTHER_CELL,
    LOOKBACK_CELL,
];

/// 嚴格 (2.2 §4): 一般開發's two reviews, 自查 after each task's 交完成單 and 你審 last.
pub const BUILTIN_STRICT: &[BuiltinCell] = &[
    CLAIM_CELL,
    PLAN_CELL,
    REVIEW_PLAN_CELL,
    CODE_CELL,
    HAND_IN_CELL,
    REVIEW_SELF_CELL,
    REVIEW_OTHER_CELL,
    REVIEW_PERSON_CELL,
    LOOKBACK_CELL,
];

/// FLOW 2.6.1 共用範本格式 (做法 r2 §1): a graph to start from, a program constant, never
/// changed or deleted by anyone. `name_key` is its GLOSSARY word; `graph` the kind of graph it
/// is for (the AI schedule's are `Schedule`, its own to add).
#[derive(Debug, Clone, Copy)]
pub struct Template {
    pub key: &'static str,
    pub name_key: &'static str,
    pub graph: aib_core::graph::GraphKind,
    pub cells: &'static [BuiltinCell],
}

/// The templates (2.6.1), for what starts a graph from one; 還原預設 takes the version 1 kept in
/// the file, which came from the same tables. The version steps that wrote the
/// built-in rulebooks' version 1 read [`BUILTIN_GENERAL`], [`BUILTIN_FAST`] and
/// [`BUILTIN_STRICT`], which are frozen as every step is (18992 2.6 r1 L1): a template whose
/// cells change gets a constant of its own here, and the built-ins a new step writing their next
/// version; a version kept is never written again (r2 N1).
pub const TEMPLATES: &[Template] = &[
    Template {
        key: RULEBOOK_GENERAL,
        name_key: GENERAL_NAME_KEY,
        graph: aib_core::graph::GraphKind::Rulebook,
        cells: BUILTIN_GENERAL,
    },
    Template {
        key: RULEBOOK_FAST,
        name_key: FAST_NAME_KEY,
        graph: aib_core::graph::GraphKind::Rulebook,
        cells: BUILTIN_FAST,
    },
    Template {
        key: RULEBOOK_STRICT,
        name_key: STRICT_NAME_KEY,
        graph: aib_core::graph::GraphKind::Rulebook,
        cells: BUILTIN_STRICT,
    },
];

/// The template `key` (2.6.1); none: not one.
pub fn template(key: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.key == key)
}

/// The built-in table of a built-in rulebook, as 還原預設 takes it: its template's cells (2.6.1).
pub fn builtin_table(rulebook: &str) -> Option<&'static [BuiltinCell]> {
    template(rulebook).map(|t| t.cells)
}

/// The cells of a built-in table.
pub fn builtin_cells(table: &[BuiltinCell]) -> Vec<Cell> {
    table
        .iter()
        .map(|b| Cell {
            key: b.kind.to_owned(),
            kind: b.kind.to_owned(),
            todo: b.todo.iter().map(|k| Line::Key((*k).to_owned())).collect(),
            rules: b
                .rules
                .iter()
                .map(|k| Rule {
                    line: Line::Key((*k).to_owned()),
                    scope: Scope::This,
                })
                .collect(),
            settings: Vec::new(),
            exits: Exits::default(),
        })
        .collect()
}

/// A built-in table as it is kept ([`cells_json`]).
pub fn builtin_json(table: &[BuiltinCell]) -> String {
    cells_json(&builtin_cells(table))
}

fn line_value(l: &Line) -> Value {
    match l {
        Line::Key(k) => json!({ "key": k }),
        Line::Text(t) => json!({ "text": t }),
    }
}

/// Cells as `rulebook_versions.cells_json` keeps them, the one writer of that text:
/// `[{"key", "kind", "todo": [{"key"} | {"text"}], "rules": [{"key" | "text", "scope"}]}]`.
pub fn cells_json(cells: &[Cell]) -> String {
    let all: Vec<Value> = cells
        .iter()
        .map(|c| {
            let rules: Vec<Value> = c
                .rules
                .iter()
                .map(|r| {
                    let mut v = line_value(&r.line);
                    v["scope"] = json!(r.scope.as_str());
                    v
                })
                .collect();
            let mut v = json!({
                "key": c.key,
                "kind": c.kind,
                "todo": c.todo.iter().map(line_value).collect::<Vec<_>>(),
                "rules": rules,
            });
            // FLOW 2.3: only when there are any, so a version written before keeps its text
            if !c.settings.is_empty() {
                v["settings"] = settings_value(&c.settings);
            }
            if !c.exits.is_default() {
                v["exits"] = exits_value(&c.exits);
            }
            v
        })
        .collect();
    Value::Array(all).to_string()
}

/// A cell's settings as kept: `{key: text | whole number | true/false | [text, …]}`.
pub fn settings_value(settings: &[(String, Setting)]) -> Value {
    let mut m = serde_json::Map::new();
    for (k, v) in settings {
        let v = match v {
            Setting::Text(t) => json!(t),
            Setting::Int(n) => json!(n),
            Setting::Flag(b) => json!(b),
            Setting::Words(w) => json!(w),
        };
        m.insert(k.clone(), v);
    }
    Value::Object(m)
}

/// Settings read back; none when a value is not text, a whole number, true/false or a list of
/// texts (R25).
pub fn settings_of(v: &Value) -> Option<Vec<(String, Setting)>> {
    v.as_object()?
        .iter()
        .map(|(k, v)| {
            let s = match v {
                Value::String(t) => Setting::Text(t.clone()),
                Value::Bool(b) => Setting::Flag(*b),
                Value::Number(n) => Setting::Int(n.as_i64()?),
                Value::Array(all) => {
                    let text = |w: &Value| w.as_str().map(str::to_owned);
                    Setting::Words(all.iter().map(text).collect::<Option<_>>()?)
                }
                _ => return None,
            };
            Some((k.clone(), s))
        })
        .collect()
}

fn verdict_word(v: Verdict) -> &'static str {
    match v {
        Verdict::Pass => "pass",
        Verdict::Fail => "fail",
    }
}

fn verdict_of(word: &str) -> Option<Verdict> {
    match word {
        "pass" => Some(Verdict::Pass),
        "fail" => Some(Verdict::Fail),
        _ => None,
    }
}

/// A cell's exits as kept (FLOW 2.3 做法 §3, §5): `{"ok"?: key, "results"?: [{"when":
/// "list_empty" | "list_nonempty" | "count_at_least" (+ "n") | "verdict" (+ "verdict"), "to",
/// "label_key"? | "label"?}], "fail"?: {"notify": true} | {"retry": 1-2} | {"goto": key} |
/// {"stop": true}}`; what is not written is not there.
pub fn exits_value(e: &Exits) -> Value {
    let mut v = json!({});
    if let Some(ok) = &e.ok {
        v["ok"] = json!(ok);
    }
    if !e.results.is_empty() {
        let results: Vec<Value> = e
            .results
            .iter()
            .map(|b| {
                let mut r = match &b.when {
                    When::ListEmpty => json!({ "when": "list_empty" }),
                    When::ListNonempty => json!({ "when": "list_nonempty" }),
                    When::CountAtLeast(n) => json!({ "when": "count_at_least", "n": n }),
                    When::VerdictIs(x) => json!({ "when": "verdict", "verdict": verdict_word(*x) }),
                };
                r["to"] = json!(b.to);
                match &b.label {
                    Label::Made => {}
                    Label::Key(k) => r["label_key"] = json!(k),
                    Label::Text(t) => r["label"] = json!(t),
                }
                r
            })
            .collect();
        v["results"] = Value::Array(results);
    }
    if let Some(f) = &e.fail {
        v["fail"] = match f {
            Fail::Notify => json!({ "notify": true }),
            Fail::Retry(n) => json!({ "retry": n }),
            Fail::Goto(k) => json!({ "goto": k }),
            Fail::Stop => json!({ "stop": true }),
        };
    }
    v
}

/// Whether `o`'s keys are all in `allowed`.
fn only_keys(o: &serde_json::Map<String, Value>, allowed: &[&str]) -> bool {
    o.keys().all(|k| allowed.contains(&k.as_str()))
}

fn branch_of(v: &Value) -> Option<Branch> {
    let o = v.as_object()?;
    let when = match o.get("when")?.as_str()? {
        "list_empty" if only_keys(o, &["when", "to", "label_key", "label"]) => When::ListEmpty,
        "list_nonempty" if only_keys(o, &["when", "to", "label_key", "label"]) => {
            When::ListNonempty
        }
        "count_at_least" if only_keys(o, &["when", "n", "to", "label_key", "label"]) => {
            When::CountAtLeast(u32::try_from(o.get("n")?.as_u64()?).ok()?)
        }
        "verdict" if only_keys(o, &["when", "verdict", "to", "label_key", "label"]) => {
            When::VerdictIs(verdict_of(o.get("verdict")?.as_str()?)?)
        }
        _ => return None,
    };
    let label = match (text_of(v, "label_key"), text_of(v, "label")) {
        (None, None) => Label::Made,
        (Some(k), None) => Label::Key(k),
        (None, Some(t)) => Label::Text(t),
        (Some(_), Some(_)) => return None,
    };
    Some(Branch {
        when,
        to: text_of(v, "to")?,
        label,
    })
}

fn fail_value_of(v: &Value) -> Option<Fail> {
    let o = v.as_object()?;
    if o.len() != 1 {
        return None;
    }
    let (k, x) = o.iter().next()?;
    match k.as_str() {
        "notify" if x.as_bool()? => Some(Fail::Notify),
        "retry" => Some(Fail::Retry(u8::try_from(x.as_u64()?).ok()?)),
        "goto" => Some(Fail::Goto(x.as_str()?.to_owned())),
        "stop" if x.as_bool()? => Some(Fail::Stop),
        _ => None,
    }
}

/// Exits read back ([`exits_value`]'s shape); none for a key or a kind of exit it does not
/// have (R25, R29: refused, not guessed). aibd reads a page's exits with this too.
pub fn exits_of(v: &Value) -> Option<Exits> {
    let o = v.as_object()?;
    if !only_keys(o, &["ok", "results", "fail"]) {
        return None;
    }
    let ok = match o.get("ok") {
        None => None,
        Some(k) => Some(k.as_str()?.to_owned()),
    };
    let results = match o.get("results") {
        None => Vec::new(),
        Some(r) => r
            .as_array()?
            .iter()
            .map(branch_of)
            .collect::<Option<Vec<_>>>()?,
    };
    let fail = match o.get("fail") {
        None => None,
        Some(f) => Some(fail_value_of(f)?),
    };
    Some(Exits { ok, results, fail })
}

fn text_of(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// A line as kept: exactly one of `key` and `text`, and `also` the only other key it may have.
fn line_of(v: &Value, also: &[&str]) -> Option<Line> {
    let o = v.as_object()?;
    if o.keys()
        .any(|k| k != "key" && k != "text" && !also.contains(&k.as_str()))
    {
        return None;
    }
    match (text_of(v, "key"), text_of(v, "text")) {
        (Some(k), None) => Some(Line::Key(k)),
        (None, Some(t)) => Some(Line::Text(t)),
        _ => None,
    }
}

/// Cells read back from `cells_json`; none when the text is not that shape (a reader refuses
/// it, R25: never a guess).
pub fn cells_of_json(text: &str) -> Option<Vec<Cell>> {
    let v: Value = serde_json::from_str(text).ok()?;
    let mut out = Vec::new();
    for c in v.as_array()? {
        let o = c.as_object()?;
        if !only_keys(o, &["key", "kind", "todo", "rules", "settings", "exits"]) {
            return None;
        }
        let todo = c
            .get("todo")?
            .as_array()?
            .iter()
            .map(|l| line_of(l, &[]))
            .collect::<Option<Vec<_>>>()?;
        let rules = c
            .get("rules")?
            .as_array()?
            .iter()
            .map(|r| {
                let scope = Scope::parse(r.get("scope")?.as_str()?)?;
                Some(Rule {
                    line: line_of(r, &["scope"])?,
                    scope,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let settings = match c.get("settings") {
            None => Vec::new(),
            Some(v) => settings_of(v)?,
        };
        let exits = match c.get("exits") {
            None => Exits::default(),
            Some(v) => exits_of(v)?,
        };
        out.push(Cell {
            key: text_of(c, "key")?,
            kind: text_of(c, "kind")?,
            todo,
            rules,
            settings,
            exits,
        });
    }
    Some(out)
}

/// Lower-case hex SHA-256 of `text`'s bytes.
pub fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A version's id: its rulebook and number (`builtin:general@2`); its event's id is made of it.
pub fn version_id(rulebook: &str, version: i64) -> String {
    format!("{rulebook}@{version}")
}

/// A rulebook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulebookRow {
    pub id: String,
    /// A word key for a built-in one.
    pub name: String,
    pub builtin: bool,
    pub at: String,
}

// ---- version 17: where a graph's cells are put (FLOW 2.3) ----

/// A rulebook's graph_ref (`rulebook:<id>`).
pub fn rulebook_graph_ref(rulebook: &str) -> String {
    format!("rulebook:{rulebook}")
}

/// A layout's mode: the person's own places, or snapped (worked out every time, none kept).
pub const LAYOUT_FREE: &str = "free";
pub const LAYOUT_SNAP: &str = "snap";

/// A layout a page saves (FLOW 2.3 做法 §1, §6): aibd checked the positions
/// (`aib_core::graph::layout_ok`) against the version's cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewLayout {
    pub graph_ref: String,
    pub version: i64,
    pub mode: String,
    pub positions: Vec<(String, i64, i64)>,
    pub by: String,
}

/// A row of `graph_layouts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutRow {
    pub id: String,
    pub graph_ref: String,
    pub version: i64,
    pub mode: String,
    pub positions_json: String,
    pub by: String,
    pub at: String,
}

/// Positions as kept: `[{"key","x","y"}]`, in the order given.
pub fn positions_json(positions: &[(String, i64, i64)]) -> String {
    let all: Vec<Value> = positions
        .iter()
        .map(|(k, x, y)| json!({ "key": k, "x": x, "y": y }))
        .collect();
    Value::Array(all).to_string()
}

/// Positions read back; none when the text is not that shape (R25).
pub fn positions_of(text: &str) -> Option<Vec<(String, i64, i64)>> {
    let v: Value = serde_json::from_str(text).ok()?;
    v.as_array()?
        .iter()
        .map(|p| {
            let o = p.as_object()?;
            if !only_keys(o, &["key", "x", "y"]) {
                return None;
            }
            Some((
                text_of(p, "key")?,
                o.get("x")?.as_i64()?,
                o.get("y")?.as_i64()?,
            ))
        })
        .collect()
}

const LAYOUT_SELECT: &str =
    "SELECT id, graph_ref, version, mode, positions_json, by, at FROM graph_layouts";

fn layout_from(r: &Row<'_>) -> rusqlite::Result<LayoutRow> {
    Ok(LayoutRow {
        id: r.get(0)?,
        graph_ref: r.get(1)?,
        version: r.get(2)?,
        mode: r.get(3)?,
        positions_json: r.get(4)?,
        by: r.get(5)?,
        at: r.get(6)?,
    })
}

/// The refusal of a layout for a version that is not the latest (18992 r1 L2): 409, the latest
/// version in the body; not kept under the key (the page reads again and sends again).
fn layout_stale(latest: i64) -> FlowRefused {
    let body = json!({
        "code": "layout_version_stale",
        "message": "a layout is saved for the latest version only",
        "latest": latest,
    });
    FlowRefused::Answer {
        status: 409,
        body: body.to_string(),
        keep: false,
    }
}

/// One version of a rulebook's cells, kept whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulebookVersion {
    pub id: String,
    pub rulebook: String,
    pub version: i64,
    pub cells_json: String,
    pub sha256: String,
    pub by: String,
    pub at: String,
    pub note: String,
}

/// A version's row with the SHA-256 of the very text kept (18992 L2).
fn version_row(
    rulebook: &str,
    version: i64,
    cells_json: String,
    by: &str,
    at: &str,
    note: &str,
) -> RulebookVersion {
    RulebookVersion {
        id: version_id(rulebook, version),
        rulebook: rulebook.to_owned(),
        version,
        sha256: sha256_hex(&cells_json),
        cells_json,
        by: by.to_owned(),
        at: at.to_owned(),
        note: note.to_owned(),
    }
}

/// What a new version's cells are: the cells_json aibd checked and made ([`cells_json`]), the
/// built-in version 1 (還原預設), or the version before the latest 還原預設 (取消還原).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellsFrom {
    Given(String),
    Default,
    UndoDefault,
}

/// A new version, at the version the page read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVersion {
    pub rulebook: String,
    pub base_version: i64,
    pub cells: CellsFrom,
    pub by: String,
}

/// A project's ai_lang as set at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingRow {
    pub id: String,
    pub project: String,
    pub ai_lang: String,
    pub by: String,
    pub at: String,
}

// ---- version 8: which rulebook an item follows, and what changing it asks (FLOW 2.2) ----

/// What made a version (2.2): a new rulebook, copied from another one's latest.
pub const NOTE_COPY: &str = "copy";
/// A copy's version 1 names what it was copied from in its note (`copy:<id>`, 2.2 §4 「從 X
/// 複製」); one written before says [`NOTE_COPY`] only (copied, from none).
pub const NOTE_COPY_FROM: &str = "copy:";

/// The note of a copy's version 1 that names the rulebook `from` it was copied from.
pub fn copy_note(from: &str) -> String {
    format!("{NOTE_COPY_FROM}{from}")
}

/// Whether a version's note says it was made as a copy: [`NOTE_COPY`] or `copy:<id>`.
pub fn is_copy_note(note: &str) -> bool {
    note == NOTE_COPY || note.starts_with(NOTE_COPY_FROM)
}

/// The rulebook a copy's note names (`copy:<id>`); none for [`NOTE_COPY`] alone or any other
/// note.
pub fn copy_source(note: &str) -> Option<&str> {
    note.strip_prefix(NOTE_COPY_FROM)
}
/// `backfills.unit_kind`: a small item, or one task.
pub const UNIT_MINOR: &str = "minor";
pub const UNIT_TASK: &str = "task";
/// `rulebook_marks.kind`.
pub const MARK_DELETED: &str = "deleted";
pub const MARK_UNDELETED: &str = "undeleted";

/// A rulebook named for a project or an item (`rulebook` none: the level above's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignRow {
    pub id: String,
    pub project: String,
    pub target: String,
    pub rulebook: Option<String>,
    pub by: String,
    pub at: String,
}

/// A task's own added rules as kept (`rules_json`: `[{"text"}]`; `[]` none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRulesRow {
    pub id: String,
    pub item: String,
    pub rules_json: String,
    pub by: String,
    pub at: String,
}

/// A 補審 the person confirmed: the unit (a small item or a task) and the review's kind, as of
/// the rulebook and version that put it there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackfillRow {
    pub id: String,
    pub project: String,
    pub unit_kind: String,
    pub unit: String,
    pub cell: String,
    pub rulebook: String,
    pub version: i64,
    pub at: String,
}

/// A rulebook's name from `at` on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameRow {
    pub id: String,
    pub rulebook: String,
    pub name: String,
    pub by: String,
    pub at: String,
}

/// A rulebook deleted or undeleted; `moved_json` the targets a delete named again
/// (`[{"target", "project", "from"}]`, `from` the rulebook it had, none: the level above's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkRow {
    pub id: String,
    pub rulebook: String,
    pub kind: String,
    pub moved_json: String,
    pub by: String,
    pub at: String,
}

/// A step with what made it, as the units' reads want it: the kind of the ticket that moved it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitMove {
    pub step: String,
    pub item: String,
    pub from: String,
    pub to: String,
    pub ticket_kind: Option<String>,
    pub ruleset: String,
    pub version: i64,
}

/// A row an act of 2.2 adds, in the order given, in one transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row8 {
    Rulebook(RulebookRow),
    Version(RulebookVersion),
    Assign(AssignRow),
    TaskRules(TaskRulesRow),
    Backfill(BackfillRow),
    Name(NameRow),
    Mark(MarkRow),
    /// A new cell of the person's own at its version 1, made with the rulebook that uses it
    /// (2.1.5).
    Custom(custom::CustomVersionRow),
}

/// What the file holds that 2.2's choices are made on, read at one moment (in a write's own
/// IMMEDIATE transaction, or a read's): every list in the order it was written (rowid).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub projects: Vec<ProjectRow>,
    /// Without their lines of 怎麼試.
    pub items: Vec<ItemRow>,
    pub rulebooks: Vec<RulebookRow>,
    /// Each rulebook's latest version.
    pub latest: Vec<RulebookVersion>,
    pub assigns: Vec<AssignRow>,
    pub names: Vec<NameRow>,
    pub marks: Vec<MarkRow>,
    pub task_rules: Vec<TaskRulesRow>,
    pub moves: Vec<UnitMove>,
    /// The verdict tickets.
    pub verdicts: Vec<TicketRow>,
    pub backfills: Vec<BackfillRow>,
    /// (step, backfill).
    pub backfill_steps: Vec<(String, String)>,
    /// The items put aside on the page now (先不做, `defers`), and every item under one.
    pub aside: BTreeSet<String>,
    /// The projects broken down, for [`layers::Layers`].
    pub broken: layers::Broken,
}

/// A refusal of [`FlowDb::plan_write`]'s plan, or [`FlowDb::add_version_checked`]'s check.
pub type Planned = std::result::Result<Vec<Row8>, FlowRefused>;
/// What [`FlowDb::add_version_checked`] asks of a new version's cells before it is written.
pub type VersionCheck = Box<dyn FnOnce(&Snapshot, &str) -> Planned + Send>;

/// A version's row as the file writes it (its SHA-256 that of the text kept).
pub fn new_version_row(
    rulebook: &str,
    version: i64,
    cells_json: String,
    by: &str,
    at: &str,
    note: &str,
) -> RulebookVersion {
    version_row(rulebook, version, cells_json, by, at, note)
}

fn all_of<T>(
    c: &Connection,
    sql: &str,
    f: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<Vec<T>> {
    let mut st = c.prepare(sql)?;
    let rows = st.query_map([], f)?;
    rows.collect()
}

fn assign_from(r: &Row<'_>) -> rusqlite::Result<AssignRow> {
    Ok(AssignRow {
        id: r.get(0)?,
        project: r.get(1)?,
        target: r.get(2)?,
        rulebook: r.get(3)?,
        by: r.get(4)?,
        at: r.get(5)?,
    })
}

fn name_from(r: &Row<'_>) -> rusqlite::Result<NameRow> {
    Ok(NameRow {
        id: r.get(0)?,
        rulebook: r.get(1)?,
        name: r.get(2)?,
        by: r.get(3)?,
        at: r.get(4)?,
    })
}

fn rb_mark_from(r: &Row<'_>) -> rusqlite::Result<MarkRow> {
    Ok(MarkRow {
        id: r.get(0)?,
        rulebook: r.get(1)?,
        kind: r.get(2)?,
        moved_json: r.get(3)?,
        by: r.get(4)?,
        at: r.get(5)?,
    })
}

fn rulebook_from(r: &Row<'_>) -> rusqlite::Result<RulebookRow> {
    Ok(RulebookRow {
        id: r.get(0)?,
        name: r.get(1)?,
        builtin: r.get::<_, i64>(2)? != 0,
        at: r.get(3)?,
    })
}

const ASSIGN_SELECT: &str = "SELECT id, project, target, rulebook, by, at FROM rulebook_assigns";
const NAME_SELECT: &str = "SELECT id, rulebook, name, by, at FROM rulebook_names";
const RB_MARK_SELECT: &str = "SELECT id, rulebook, kind, moved_json, by, at FROM rulebook_marks";

/// [`Snapshot`] as `c` reads it now.
fn snapshot_in(c: &Connection) -> rusqlite::Result<Snapshot> {
    let projects = all_of(
        c,
        &format!("SELECT {PROJECT_COLS} FROM projects"),
        project_from,
    )?;
    let items = all_of(
        c,
        &format!("SELECT {ITEM_COLS} FROM items ORDER BY level, parent, ord"),
        item_from,
    )?;
    let rulebooks = all_of(
        c,
        "SELECT id, name, builtin, at FROM rulebooks ORDER BY rowid",
        rulebook_from,
    )?;
    let latest = all_of(
        c,
        &format!(
            "{VERSION_SELECT} v WHERE v.version = (SELECT MAX(q.version) FROM rulebook_versions q
             WHERE q.rulebook = v.rulebook) ORDER BY v.rowid"
        ),
        version_from,
    )?;
    let assigns = all_of(c, &format!("{ASSIGN_SELECT} ORDER BY rowid"), assign_from)?;
    let names = all_of(c, &format!("{NAME_SELECT} ORDER BY rowid"), name_from)?;
    let marks = all_of(c, &format!("{RB_MARK_SELECT} ORDER BY rowid"), rb_mark_from)?;
    let task_rules = all_of(
        c,
        "SELECT id, item, rules_json, by, at FROM task_rules ORDER BY rowid",
        |r| {
            Ok(TaskRulesRow {
                id: r.get(0)?,
                item: r.get(1)?,
                rules_json: r.get(2)?,
                by: r.get(3)?,
                at: r.get(4)?,
            })
        },
    )?;
    let moves = all_of(
        c,
        "SELECT s.id, s.item, s.from_cell, s.to_cell, t.kind, s.ruleset, s.ruleset_version
         FROM steps s LEFT JOIN tickets t ON t.id = s.ticket ORDER BY s.rowid",
        |r| {
            Ok(UnitMove {
                step: r.get(0)?,
                item: r.get(1)?,
                from: r.get(2)?,
                to: r.get(3)?,
                ticket_kind: r.get(4)?,
                ruleset: r.get(5)?,
                version: r.get(6)?,
            })
        },
    )?;
    let verdicts = all_of(
        c,
        &format!("{TICKET_SELECT} WHERE kind = 'verdict' ORDER BY rowid"),
        ticket_from,
    )?;
    let backfills = all_of(
        c,
        "SELECT id, project, unit_kind, unit, cell, rulebook, version, at FROM backfills
         ORDER BY rowid",
        |r| {
            Ok(BackfillRow {
                id: r.get(0)?,
                project: r.get(1)?,
                unit_kind: r.get(2)?,
                unit: r.get(3)?,
                cell: r.get(4)?,
                rulebook: r.get(5)?,
                version: r.get(6)?,
                at: r.get(7)?,
            })
        },
    )?;
    let backfill_steps = all_of(
        c,
        "SELECT step, backfill FROM backfill_steps ORDER BY rowid",
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(Snapshot {
        projects,
        items,
        rulebooks,
        latest,
        assigns,
        names,
        marks,
        task_rules,
        moves,
        verdicts,
        backfills,
        backfill_steps,
        aside: aside_now_in(c)?,
        broken: layers::broken_in(c)?,
    })
}

/// The items whose last 先不做 or 加回來 is a 先不做, and every item under one.
fn aside_now_in(c: &Connection) -> rusqlite::Result<BTreeSet<String>> {
    let mut st = c.prepare(
        "WITH RECURSIVE out(id) AS (
             SELECT d.item FROM defers d WHERE d.action = ?1
                AND d.rowid = (SELECT MAX(q.rowid) FROM defers q WHERE q.item = d.item)
             UNION
             SELECT i.id FROM items i JOIN out ON i.parent = out.id)
         SELECT id FROM out",
    )?;
    let ids = st.query_map(params![DEFER], |r| r.get(0))?;
    ids.collect()
}

/// One of 2.2's rows written in the caller's transaction (`journaled` 0 where it has an event).
fn insert_row8(tx: &Transaction<'_>, row: &Row8) -> rusqlite::Result<usize> {
    match row {
        Row8::Rulebook(b) => tx.execute(
            "INSERT INTO rulebooks (id, name, builtin, at) VALUES (?1, ?2, ?3, ?4)",
            params![b.id, b.name, i64::from(b.builtin), b.at],
        ),
        Row8::Version(v) => insert_version(tx, v, false),
        Row8::Assign(a) => tx.execute(
            "INSERT INTO rulebook_assigns (id, project, target, rulebook, by, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![a.id, a.project, a.target, a.rulebook, a.by, a.at],
        ),
        Row8::TaskRules(t) => tx.execute(
            "INSERT INTO task_rules (id, item, rules_json, by, at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![t.id, t.item, t.rules_json, t.by, t.at],
        ),
        Row8::Backfill(b) => tx.execute(
            "INSERT INTO backfills (id, project, unit_kind, unit, cell, rulebook, version, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                b.id,
                b.project,
                b.unit_kind,
                b.unit,
                b.cell,
                b.rulebook,
                b.version,
                b.at
            ],
        ),
        Row8::Name(n) => tx.execute(
            "INSERT INTO rulebook_names (id, rulebook, name, by, at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![n.id, n.rulebook, n.name, n.by, n.at],
        ),
        Row8::Mark(m) => tx.execute(
            "INSERT INTO rulebook_marks (id, rulebook, kind, moved_json, by, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![m.id, m.rulebook, m.kind, m.moved_json, m.by, m.at],
        ),
        Row8::Custom(v) => custom::insert_new_in(tx, v),
    }
}

const VERSION_SELECT: &str =
    "SELECT id, rulebook, version, cells_json, sha256, by, at, note FROM rulebook_versions";

fn version_from(r: &Row<'_>) -> rusqlite::Result<RulebookVersion> {
    Ok(RulebookVersion {
        id: r.get(0)?,
        rulebook: r.get(1)?,
        version: r.get(2)?,
        cells_json: r.get(3)?,
        sha256: r.get(4)?,
        by: r.get(5)?,
        at: r.get(6)?,
        note: r.get(7)?,
    })
}

/// A version of `rulebook`: `version`, or the latest when none.
fn version_in(
    c: &Connection,
    rulebook: &str,
    version: Option<i64>,
) -> rusqlite::Result<Option<RulebookVersion>> {
    match version {
        Some(v) => c
            .query_row(
                &format!("{VERSION_SELECT} WHERE rulebook = ?1 AND version = ?2"),
                params![rulebook, v],
                version_from,
            )
            .optional(),
        None => c
            .query_row(
                &format!("{VERSION_SELECT} WHERE rulebook = ?1 ORDER BY version DESC LIMIT 1"),
                params![rulebook],
                version_from,
            )
            .optional(),
    }
}

fn insert_version(
    tx: &Transaction<'_>,
    v: &RulebookVersion,
    journaled: bool,
) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO rulebook_versions (id, rulebook, version, cells_json, sha256, by, at, note,
                                        journaled)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            v.id,
            v.rulebook,
            v.version,
            v.cells_json,
            v.sha256,
            v.by,
            v.at,
            v.note,
            i64::from(journaled)
        ],
    )
}

const SETTING_SELECT: &str = "SELECT id, project, ai_lang, by, at FROM dev_flow_settings";

fn setting_from(r: &Row<'_>) -> rusqlite::Result<SettingRow> {
    Ok(SettingRow {
        id: r.get(0)?,
        project: r.get(1)?,
        ai_lang: r.get(2)?,
        by: r.get(3)?,
        at: r.get(4)?,
    })
}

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

/// The SHA-256 of a 怎麼試 text as aibd makes it (this crate hashes nothing): a lock of 怎麼試
/// is in force while its value is the item's text's (18992 REVIEW 5.1 碼 N2).
pub type TestsHash = fn(&str) -> String;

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
/// [`ItemMark::kind`]: the breakdown version an item is of (its value; 18992 r1 L1).
pub const MARK_FROM_BREAKDOWN: &str = "from_breakdown";
/// `item_marks.kind` of a 「對話討論」 item, the one a 遇事不決 started from a thread hangs on
/// (DESIGN-r40-council-autoitem r4); its value the project it is for, "" for the default
/// 「共同對話」. Written with the item and its skip in one transaction ([`FlowDb::add_chat_item`]).
pub const MARK_CHAT_ITEM: &str = "chat_item";

/// A [`MARK_CHAT_ITEM`] mark: its item, that item's project, the mark's value, when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMark {
    pub item: String,
    pub project: String,
    pub value: String,
    pub at: String,
}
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
/// are placed 1, 2, … in it) and its 要先有, `(item, needs)` ids of this breakdown. `who` is
/// the breaker aibd checked and `breaker_row` the breaker row it read (`None`: none named, the
/// talk's collector); both and `draft_version` (the latest, confirmed) are read again in the
/// write (afb95 REVIEW ef01b0ff7 L1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBreakdown {
    pub id: String,
    pub project: String,
    pub draft_version: i64,
    pub breaker_row: Option<String>,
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
pub struct ItemMark {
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

/// What a 先不做 was decided on, checked in its own write: the tree as read (the page), or the
/// item's own rev (`dev_flow_item_skip`, what a page opened before 3.3.8 sends).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeferAt {
    Tree(i64),
    Item(i64),
}

/// A 先不做 (5.1.3) at what was read: the item, the person's reason, and the running spans
/// of the tasks it puts aside, ended in its own transaction (18992 r1 L3: aibd ends them, it
/// does not wait for the AI). Each row after the first is `<id>.<n>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeferAct {
    pub id: String,
    pub item: String,
    pub reason: Option<String>,
    pub at: DeferAt,
    pub who: String,
    pub close: Vec<SpanClose>,
    /// Every task run under the item (aibd's names): a span of one that runs and `close` does
    /// not end is `StepMoved` (18992 REVIEW 5.1 碼 L1: opened after aibd read them).
    pub runs: Vec<String>,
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
    pub marks: Vec<ItemMark>,
    pub prereqs: Vec<PrereqRow>,
    pub defers: Vec<DeferRow>,
    pub breaker: Option<BreakerRow>,
    pub started: bool,
    /// The projects broken down, for [`layers::Layers`].
    pub broken: layers::Broken,
}

/// A round in 要先有, from an item back to it; none when there is none. `items` are the tree's
/// (an item, the one above it), `edges` the 要先有 (an item, what it needs). What an item needs is
/// needed by every task under it, and it has what it needs only once every task under that is
/// walked (2.4.5 B 做法 r5 §2): the round is looked for among the tasks, so two small items with
/// a task each that needs the other small item are one. Pure, so aibd checks a breakdown's keys
/// with it before anything is written.
pub fn needs_round(
    items: &[(String, Option<String>)],
    edges: &[(String, String)],
) -> Option<Vec<String>> {
    // an item twice: `w` it waits for what it and those above it need, `h` all under it handed on
    let (waits, whole) = (|id: &str| format!("w{id}"), |id: &str| format!("h{id}"));
    let above: BTreeSet<&str> = items.iter().filter_map(|(_, up)| up.as_deref()).collect();
    let mut ways: Vec<(String, String)> = Vec::new();
    for (id, up) in items {
        if let Some(up) = up {
            ways.push((waits(id), waits(up)));
            ways.push((whole(up), whole(id)));
        }
        if !above.contains(id.as_str()) {
            ways.push((whole(id), waits(id)));
        }
    }
    ways.extend(edges.iter().map(|(a, b)| (waits(a), whole(b))));
    let round = needs_cycle(&ways)?;
    let mut ids: Vec<String> = round.iter().map(|n| n[1..].to_owned()).collect();
    ids.dedup();
    Some(ids)
}

/// A round in `edges`, from one of them back to it; none when there is none.
fn needs_cycle(edges: &[(String, String)]) -> Option<Vec<String>> {
    let mut next: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (a, b) in edges {
        next.entry(a.as_str()).or_default().push(b.as_str());
    }
    // one three-colour walk, O(V+E) (18992 REVIEW 5.1 碼 N3): `on` is the path now (grey),
    // `done` an item whose every way on was walked (black)
    let mut done: BTreeSet<&str> = BTreeSet::new();
    for &start in next.keys() {
        if done.contains(start) {
            continue;
        }
        let mut on: Vec<&str> = vec![start];
        let mut at: Vec<usize> = vec![0];
        while let (Some(&x), Some(i)) = (on.last(), at.last_mut()) {
            let ways = next.get(x).map(Vec::as_slice).unwrap_or_default();
            let Some(&n) = ways.get(*i) else {
                done.insert(x);
                on.pop();
                at.pop();
                continue;
            };
            *i += 1;
            if let Some(from) = on.iter().position(|o| *o == n) {
                let mut round: Vec<String> = on[from..].iter().map(|o| (*o).to_owned()).collect();
                round.push(n.to_owned());
                return Some(round);
            }
            if !done.contains(n) {
                on.push(n);
                at.push(0);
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
        at = now
            .iter()
            .find(|i| i.id == x)
            .and_then(|i| i.parent.clone());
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
    while let Some(up) = now
        .iter()
        .find(|i| i.id == at)
        .and_then(|i| i.parent.clone())
    {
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

/// An item's tickets in the order filed.
fn tickets_sql() -> String {
    format!("{TICKET_SELECT} WHERE item = ?1 ORDER BY rowid")
}

/// An item's latest ticket of a kind.
fn last_ticket_sql() -> String {
    format!("{TICKET_SELECT} WHERE item = ?1 AND kind = ?2 ORDER BY rowid DESC LIMIT 1")
}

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
        &last_ticket_sql(),
        params![item, TicketKind::Done.as_str()],
        ticket_from,
    )
    .optional()
}

const REVIEWED_SQL: &str =
    "SELECT id FROM tickets WHERE item = ?1 AND kind = ?2 ORDER BY rowid DESC LIMIT 1";

/// The id of the ticket a review filed now is about: the latest claim (審做法), else the latest
/// done.
fn reviewed_in(c: &Connection, item: &str, of: ReviewOf) -> rusqlite::Result<Option<String>> {
    let kind = match of {
        ReviewOf::Plan => TicketKind::Claim,
        ReviewOf::Done | ReviewOf::SelfCheck => TicketKind::Done,
    };
    c.query_row(REVIEWED_SQL, params![item, kind.as_str()], |r| r.get(0))
        .optional()
}

/// An after-merge mark's kinds ([`V_CLEAN_DUE`]).
pub const MARK_MERGED: &str = "merged";
pub const MARK_LISTED: &str = "listed";
pub const MARK_CONFIRMED: &str = "confirmed";

fn insert_after_mark(c: &Connection, m: &AfterMarkRow) -> rusqlite::Result<usize> {
    c.execute(
        "INSERT INTO afterclean_marks (id, item, kind, ref, at_ms, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![m.id, m.item, m.kind, m.r#ref, m.at_ms, m.at],
    )
}

fn after_mark_from(r: &Row<'_>) -> rusqlite::Result<AfterMarkRow> {
    Ok(AfterMarkRow {
        id: r.get(0)?,
        item: r.get(1)?,
        kind: r.get(2)?,
        r#ref: r.get(3)?,
        at_ms: r.get(4)?,
        at: r.get(5)?,
    })
}

fn insert_cleanup(c: &Connection, r: &CleanupRow) -> rusqlite::Result<usize> {
    c.execute(
        "INSERT INTO cleanups (id, list, seat, name, bytes, result, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![r.id, r.list, r.seat, r.name, r.bytes, r.result, r.at],
    )
}

const FILE_TRASH_SELECT: &str = "SELECT id, item, list, seat, trash_name, orig_path, size, \
                                 sha256, at_ms, at FROM file_trash";

fn file_trash_from(r: &Row<'_>) -> rusqlite::Result<FileTrashRow> {
    Ok(FileTrashRow {
        id: r.get(0)?,
        item: r.get(1)?,
        list: r.get(2)?,
        seat: r.get(3)?,
        trash_name: r.get(4)?,
        orig_path: r.get(5)?,
        size: r.get(6)?,
        sha256: r.get(7)?,
        at_ms: r.get(8)?,
        at: r.get(9)?,
    })
}

/// A trash row with no end yet.
const NOT_ENDED: &str = "WHERE id NOT IN (SELECT trash_row FROM trash_ends)";

const BRANCH_TRASH_SELECT: &str =
    "SELECT id, item, list, seat, branch, sha, at_ms, at FROM branch_trash";

fn branch_trash_from(r: &Row<'_>) -> rusqlite::Result<BranchTrashRow> {
    Ok(BranchTrashRow {
        id: r.get(0)?,
        item: r.get(1)?,
        list: r.get(2)?,
        seat: r.get(3)?,
        branch: r.get(4)?,
        sha: r.get(5)?,
        at_ms: r.get(6)?,
        at: r.get(7)?,
    })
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

/// An item's steps in the order taken.
fn steps_sql() -> String {
    format!("{STEP_SELECT} WHERE item = ?1 ORDER BY rowid")
}

/// An item's last `n` steps, the last one first.
fn last_steps_sql(n: u8) -> String {
    format!("{STEP_SELECT} WHERE item = ?1 ORDER BY rowid DESC LIMIT {n}")
}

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

/// Whether the person sent `done` back (a 「不對」 on it, 甲段其餘 §E; 18992 31t r1 N3).
fn done_sent_back_in(c: &Connection, done: &str) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM item_sendbacks WHERE done_ticket = ?1)",
        params![done],
        |r| r.get(0),
    )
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

const LOOKBACK_SELECT: &str = "SELECT id, task, run, who, done_pct, others_now_json, \
    others_moved_json, unread_ids_json, adjust, suggestions_json, no_suggestions, read_json, \
    closed_ids_json, failed_ids_json, status, summary, at FROM lookbacks";

fn lookback_from(r: &Row<'_>) -> rusqlite::Result<LookbackRow> {
    let no: i64 = r.get(10)?;
    Ok(LookbackRow {
        id: r.get(0)?,
        task: r.get(1)?,
        run: r.get(2)?,
        who: r.get(3)?,
        done_pct: r.get(4)?,
        others_now_json: r.get(5)?,
        others_moved_json: r.get(6)?,
        unread_ids_json: r.get(7)?,
        adjust: r.get(8)?,
        suggestions_json: r.get(9)?,
        no_suggestions: no != 0,
        read_json: r.get(11)?,
        closed_ids_json: r.get(12)?,
        failed_ids_json: r.get(13)?,
        status: r.get(14)?,
        summary: r.get(15)?,
        at: r.get(16)?,
    })
}

fn lookbacks_where(c: &Connection, col: &str, value: &str) -> rusqlite::Result<Vec<LookbackRow>> {
    let mut st = c.prepare(&format!(
        "{LOOKBACK_SELECT} WHERE {col} = ?1 ORDER BY rowid"
    ))?;
    let rows = st.query_map(params![value], lookback_from)?;
    rows.collect()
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
    review: ReviewOf,
) -> rusqlite::Result<Option<FlowRefused>> {
    if let Filer::Seat(seat) = filer {
        let named = match (kind, review) {
            (TicketKind::Claim | TicketKind::Done, _) => seats_in(c, item, Role::Write)?,
            (TicketKind::Review, ReviewOf::SelfCheck) => seats_in(c, item, Role::Write)?,
            (TicketKind::Review, ReviewOf::Done | ReviewOf::Plan) => {
                seats_in(c, item, Role::Review)?
            }
            (TicketKind::Verdict, _) => Vec::new(),
        };
        if !named.contains(seat) {
            return Ok(Some(FlowRefused::NotAssigned));
        }
    }
    let who = filer.who();
    if kind == TicketKind::Review {
        match (latest_done_in(c, item)?, review) {
            (_, ReviewOf::Plan) => {}
            (None, _) => return Ok(Some(FlowRefused::NoDoneTicket)),
            (Some(d), ReviewOf::Done) if d.who == who => {
                return Ok(Some(FlowRefused::ReviewerIsAuthor));
            }
            (Some(_), _) => {}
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
/// `w.after`, a span to end no longer runs, or a rollback of its project runs (6.2.2 §2.1; every
/// step of every way in is written here, so none moves under it), or the words of the person's
/// own cell are no longer its latest version's (the caller then drops the transaction).
///
/// `true` is also a step into a tester's cell with no room: the wait is written in its place
/// ([`testers::hold_in`]); [`FlowDb::step`] says whether the step was.
fn move_in(tx: &Transaction<'_>, w: &StepWrite) -> Result<bool> {
    if rolling_back_in(tx, &w.step.item)? {
        return Ok(false);
    }
    if last_step_in(tx, &w.step.item)? != w.after {
        return Ok(false);
    }
    if let Some(g) = &w.gate {
        if !gate_holds(tx, g)? {
            return Ok(false);
        }
    }
    let s = &w.step;
    // 2.4.6, afb95 on 5b0e160f4 M1: no other way on past the cells a done waits to be tested in
    if testers::kept_here_in(tx, w)? {
        return Ok(false);
    }
    // 2.4.6 §1: a test cell takes one task of its seat at a time; the others wait where they stand
    match testers::room_of_in(tx, w)? {
        testers::Enter::Goes => {}
        testers::Enter::Waits(key) => return testers::hold_in(tx, w, key),
        testers::Enter::Stale => return Ok(false),
    }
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
    if let Some(lang) = &w.lang {
        tx.execute(
            "INSERT INTO step_langs (step, ai_lang) VALUES (?1, ?2)",
            params![s.id, lang],
        )?;
    }
    if let Some(b) = &w.backfill {
        tx.execute(
            "INSERT INTO backfill_steps (step, backfill) VALUES (?1, ?2)",
            params![s.id, b],
        )?;
    }
    testers::went_in(tx, &s.item, &s.at)?;
    // FLOW 2.4 §1 (aeb5c r3 N1): a step into a custom cell keeps the version it entered at
    if !custom::step_custom_in(tx, w)? {
        return Ok(false);
    }
    Ok(chain_in(tx, &w.close, &w.open)? == SpanWrite::Done)
}

/// [`UnitGate`] read again in the write's transaction: the other tasks at the last steps the
/// move was decided on, and the review's round not sent yet (then written here).
fn gate_holds(tx: &Transaction<'_>, g: &UnitGate) -> Result<bool> {
    for (other, seen) in &g.others {
        let now: Option<String> = tx
            .query_row(
                "SELECT id FROM steps WHERE item = ?1 ORDER BY rowid DESC LIMIT 1",
                params![other],
                |r| r.get(0),
            )
            .optional()?;
        if now != *seen {
            return Ok(false);
        }
    }
    let Some(call) = &g.call else {
        return Ok(true);
    };
    let sent: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM review_calls WHERE unit = ?1 AND cell = ?2 AND round = ?3",
            params![call.unit, call.cell, call.round],
            |r| r.get(0),
        )
        .optional()?;
    if sent.is_some() {
        return Ok(false);
    }
    insert_call(tx, call)?;
    Ok(true)
}

fn insert_call(tx: &Transaction<'_>, c: &ReviewCall) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO review_calls (unit, cell, round, step, at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![c.unit, c.cell, c.round, c.step, c.at],
    )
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

/// An item added beside a breakdown is of its latest version (18992 r1 L1: in the tree now);
/// `latest` none: never broken down, nothing to mark.
fn mark_latest_in(
    tx: &Transaction<'_>,
    latest: Option<i64>,
    item: &str,
    at: &str,
) -> rusqlite::Result<()> {
    if let Some(v) = latest {
        let id = format!("{item}:{MARK_FROM_BREAKDOWN}");
        mark_in(tx, &id, item, MARK_FROM_BREAKDOWN, &v.to_string(), at)?;
    }
    Ok(())
}

/// The 怎麼試 of the item of version `latest` the AI keyed `key`, when the person confirmed it
/// (5.1.1 第 2 條) and the lock is in force: its value is `hash` of the text now, as the page
/// reads `tests_locked` (18992 REVIEW 5.1 碼 N2: a 怎麼試 changed on the page since is not).
fn locked_by_key_in(
    c: &Connection,
    project: &str,
    latest: Option<i64>,
    key: &str,
    hash: TestsHash,
) -> rusqlite::Result<Option<String>> {
    let Some(v) = latest else {
        return Ok(None);
    };
    let got: Option<(String, String)> = c
        .query_row(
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
        .optional()?;
    Ok(got.and_then(|(text, sha)| (hash(&text) == sha).then_some(text)))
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
        params![d.id, d.project, d.item, d.action, d.reason, d.parent, d.position, d.who, d.at],
    )
}

/// Whether a span of `runs` runs now that `close` does not end (18992 REVIEW 5.1 碼 L1).
fn open_unplanned_in(
    c: &Connection,
    runs: &[String],
    close: &[SpanClose],
) -> rusqlite::Result<bool> {
    let mut st = c.prepare("SELECT id, run FROM spans WHERE end_at IS NULL")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (id, run) = row?;
        if runs.contains(&run) && !close.iter().any(|x| x.id == id) {
            return Ok(true);
        }
    }
    Ok(false)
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

/// Whether the item or one above it is put aside (先不做): by the split's way, or by the older
/// `skip_at`; nothing is taken on either.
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
        let q = "SELECT parent, skip_at IS NOT NULL FROM items WHERE id = ?1";
        let row = c
            .query_row(q, params![id], |r| {
                Ok((r.get::<_, Option<String>>(0)?, r.get::<_, bool>(1)?))
            })
            .optional()?;
        let (up, skipped) = row.unwrap_or_default();
        if skipped {
            return Ok(true);
        }
        at = up;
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
        // 3.3.6: no task and nothing under it, it would be counted nowhere and called by nobody
        let broken = layers::broken_in(c)?;
        let under = now.iter().any(|i| i.parent.as_ref() == Some(&item.id));
        if !under && !layers::Layers::of(&now, &broken).is_task(item) {
            return Ok(Some(FlowRefused::EmptySmallItem));
        }
    }
    Ok(None)
}

/// The place (1 the first) of `id` among `sibs`; past the last when it is not there.
fn place_of(sibs: &[String], id: &str) -> i64 {
    let at = sibs
        .iter()
        .position(|s| s.as_str() == id)
        .unwrap_or(sibs.len());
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
          ORDER BY r.rowid DESC
          LIMIT 1",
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

/// AI Dev Flow's database: one writer thread, read connections lent and kept (flow/reader.rs).
///
/// While one is open, this program must not open the file in another way than by SQLite and close
/// it: on macOS and Linux that lets go of every lock the process has on it (18992, 3.3.7 N4).
pub struct FlowDb {
    path: PathBuf,
    /// The calls whose letter did not go, and why ([`FlowDb::call_untold`]); of this run.
    untold: std::sync::Mutex<BTreeMap<String, &'static str>>,
    idle: reader::Idle,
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
            untold: std::sync::Mutex::default(),
            idle: reader::Idle::default(),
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
        let answer = self.write_later(f)?;
        answer.recv().map_err(|_| StoreError::WriterGone)?
    }

    /// `f` handed to the writer; its answer comes on the channel. Refused on a thread the
    /// writer waits for ([`FlowDb::calls_turn`]'s judge): it would never be answered.
    fn write_later<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<mpsc::Receiver<Result<T>>> {
        if calls::judging() {
            return Err(StoreError::Invalid(
                "seat_calls: the judge of a turn only reads",
            ));
        }
        let (rtx, rrx) = mpsc::sync_channel(1);
        let job: Job = Box::new(move |c| {
            let _ = rtx.send(f(c));
        });
        self.tx
            .as_ref()
            .ok_or(StoreError::WriterGone)?
            .send(job)
            .map_err(|_| StoreError::WriterGone)?;
        Ok(rrx)
    }

    fn read(&self) -> Result<reader::Reader<'_>> {
        let open = || -> rusqlite::Result<Connection> {
            let c = Connection::open_with_flags(
                &self.path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            c.busy_timeout(Duration::from_secs(5))?;
            Ok(c)
        };
        Ok(self.idle.lend(open)?)
    }

    /// How often a read asked for a connection, and how many were opened, since the file was.
    pub fn read_counts(&self) -> (u64, u64) {
        self.idle.counts()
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
        self.add_item_as(it, None, None, key, keep, answer)
    }

    /// [`FlowDb::add_item`] for a 「對話討論」 item (DESIGN-r40-council-autoitem r3): in the same
    /// transaction it is put aside (`skip_at` now, `skip_why`), so no reader ever sees it as a
    /// task to take, and marked [`MARK_CHAT_ITEM`] with `chat_of`.
    pub fn add_chat_item(
        &self,
        it: NewItem,
        chat_of: &str,
        skip_why: &str,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ItemRow) -> String + Send + 'static,
    ) -> Result<Wrote<ItemRow>> {
        let chat = Some((chat_of.to_owned(), skip_why.to_owned()));
        self.add_item_as(it, None, chat, key, keep, answer)
    }

    /// The [`MARK_CHAT_ITEM`] marks of `value` ("" the default project's), oldest first.
    pub fn chat_marks(&self, value: &str) -> Result<Vec<ChatMark>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT m.item, i.project, m.value, m.at FROM item_marks m JOIN items i ON i.id = m.item
              WHERE m.kind = ?1 AND m.value = ?2 ORDER BY m.rowid",
        )?;
        let rows = st.query_map(params![MARK_CHAT_ITEM, value], |r| {
            Ok(ChatMark {
                item: r.get(0)?,
                project: r.get(1)?,
                value: r.get(2)?,
                at: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Every item and project a [`MARK_CHAT_ITEM`] names: the items, and the projects of the
    /// default's ("" marks), so a tree or a list leaves them out (9ad07 Q1: r40b draws none).
    pub fn chat_hidden(&self) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT m.item, i.project, m.value FROM item_marks m JOIN items i ON i.id = m.item
              WHERE m.kind = ?1",
        )?;
        let rows = st.query_map(params![MARK_CHAT_ITEM], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let (mut items, mut projects) = (BTreeSet::new(), BTreeSet::new());
        for row in rows {
            let (item, project, value) = row?;
            items.insert(item);
            if value.is_empty() {
                projects.insert(project);
            }
        }
        Ok((items, projects))
    }

    /// Whether `item` is in its project's tree now ([`current_items_in`]).
    pub fn in_tree_now(&self, item: &str) -> Result<bool> {
        let c = self.read()?;
        let Some(row) = item_in(&c, item)? else {
            return Ok(false);
        };
        Ok(current_items_in(&c, &row.project)?
            .iter()
            .any(|i| i.id == item))
    }

    /// [`FlowDb::add_item`]; with `small` (FLOW 6.2.1) the task is made in the fast lane in the
    /// same transaction: its [`MARK_SMALL`] mark and its rulebook 快速通道 (`small`, a
    /// `rulebook_assigns` row naming it, its event to journal).
    fn add_item_as(
        &self,
        it: NewItem,
        small: Option<AssignRow>,
        chat: Option<(String, String)>,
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
            mark_latest_in(&tx, split, &it.id, &key.at)?;
            if let Some(a) = &small {
                let id = format!("{}:{MARK_SMALL}", it.id);
                mark_in(&tx, &id, &it.id, MARK_SMALL, "1", &key.at)?;
                insert_row8(&tx, &Row8::Assign(a.clone()))?;
            }
            if let Some((of, why)) = &chat {
                tx.execute(
                    "UPDATE items SET skip_at = ?2, skip_why = ?3 WHERE id = ?1",
                    params![it.id, key.at, why],
                )?;
                let id = format!("{}:{MARK_CHAT_ITEM}", it.id);
                mark_in(&tx, &id, &it.id, MARK_CHAT_ITEM, of, &key.at)?;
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
                let now = current_items_in(&tx, &item.project)?;
                // 18992 REVIEW 5.1 碼 N1: an older breakdown's item moves nothing
                if !now.iter().any(|i| i.id == item.id) {
                    return refused(tx, &key, keep, FlowRefused::NotCurrent);
                }
                if m.parent != item.parent {
                    return refused(tx, &key, keep, FlowRefused::MoveAcrossParents);
                }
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
            if let Some(r) = may_file_in(&tx, &item.id, t.kind, &filer, extra.review)? {
                return refused(tx, &key, keep, r);
            }
            if let (TicketKind::Review, Some(about)) = (t.kind, &extra.about) {
                let now = reviewed_in(&tx, &item.id, extra.review)?.unwrap_or_default();
                if now != *about {
                    return refused(tx, &key, keep, FlowRefused::TicketChanged(now));
                }
            }
            if let Some(was) = &extra.folder {
                if folders::last_in(&tx, &item.project)?.map(|r| r.id) != *was {
                    return refused(tx, &key, keep, FlowRefused::StepMoved);
                }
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
            // FLOW 2.6 (r2 M1, L1): a task's run starts at its claim, a real one (the flow has no
            // dry run of its own); written once, in the claim's own transaction
            if matches!(t.kind, TicketKind::Claim) {
                dry::run_starts_in(&tx, &row.item, dry::RunMode::Real, &row.at)?;
            }
            if let Some(ch) = &extra.check {
                tx.execute(
                    "INSERT INTO ticket_checks (ticket, item, head, about, verdict, checks, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![row.id, row.item, ch.head, ch.about, ch.verdict, ch.checks, row.at],
                )?;
            }
            if extra.still.is_some() && last_step_in(&tx, &row.item)? != extra.still {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
            // FLOW 6.2 (R10): the wait that holds the move is the ticket's, written or not with it
            if let Some(w) = &extra.wait {
                put_wait_in(&tx, w)?;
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
    /// since is `DoneChanged` and nothing is written (做法 r3 §2A, afb95 M1); one the person sent
    /// back (不對) is `DoneSentBack` (18992 31t r1 N3).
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
            if done_sent_back_in(&tx, &done_id)? {
                return refused(tx, &key, keep, FlowRefused::DoneSentBack);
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
    /// transaction. None on an item put aside (`ItemDeferred`): it moves no step. Each line named
    /// must be a line of 怎麼試 in force now (`LineMissing` with the first that is not); nothing is
    /// written then.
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
            let latest = latest_done_in(&tx, &item.id)?.map(|d| d.id);
            let Some(latest) = latest else {
                return refused(tx, &key, keep, FlowRefused::NoDoneTicket);
            };
            // put aside it would not go back to its writer, and brought back nobody is called
            let put_aside = aside_in(&tx, &item.id)?;
            if put_aside {
                return refused(tx, &key, keep, FlowRefused::ItemDeferred);
            }
            // a done filed since the page read it: this 不對 is on an older one
            let back_on_an_older_done = latest != done_id;
            if back_on_an_older_done {
                return refused(tx, &key, keep, FlowRefused::DoneChanged);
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
            // 2.4.6: nor does the seat that tests it
            if r.active && testers::tester_in(&tx, &r.item)?.as_ref() == Some(&r.seat) {
                let why = custom::said(
                    409,
                    "tester_has_role",
                    "this seat tests the task: another one writes or reviews it",
                    false,
                );
                return refused(tx, &key, keep, why);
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
        let defers: Vec<DeferRow> = {
            let q = format!(
                "{DEFER_SELECT} WHERE project = ?1 AND action = ?2
                    AND rowid = (SELECT MAX(q.rowid) FROM defers q WHERE q.item = defers.item)"
            );
            let mut st = tx.prepare(&q)?;
            let rows = st.query_map(params![project, DEFER], defer_from)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        Ok(Some(Tree {
            project: p,
            items,
            broken: layers::broken_in(&tx)?,
            defers,
        }))
    }

    /// An item's tickets in the order filed.
    pub fn tickets_of(&self, item: &str) -> Result<Vec<TicketRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&tickets_sql())?;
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
        let mut st = c.prepare(&steps_sql())?;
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

    /// Whether the person said 「不對」 to the item's latest done: the writer hands it in again
    /// before anything else of it goes on.
    pub fn sent_back_now(&self, item: &str) -> Result<bool> {
        let c = self.read()?;
        Ok(match latest_done_in(&c, item)? {
            Some(d) => done_sent_back_in(&c, &d.id)?,
            None => false,
        })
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
        self.may_file_as(item, kind, filer, ReviewOf::Done)
    }

    /// [`FlowDb::may_file`] for a review of `review` (2.2: 審做法 needs no done, 自查 is the
    /// writer's).
    pub fn may_file_as(
        &self,
        item: &str,
        kind: TicketKind,
        filer: &Filer,
        review: ReviewOf,
    ) -> Result<Option<FlowRefused>> {
        let c = self.read()?;
        Ok(may_file_in(&c, item, kind, filer, review)?)
    }

    /// The item's last step move, if it has any.
    pub fn last_step(&self, item: &str) -> Result<Option<StepRow>> {
        let c = self.read()?;
        Ok(c.query_row(&last_steps_sql(1), params![item], step_from)
            .optional()?)
    }

    /// The item's last two step moves, the last one first.
    pub fn last_two_steps(&self, item: &str) -> Result<Vec<StepRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&last_steps_sql(2))?;
        let rows = st.query_map(params![item], step_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// A step move that rests on no new ticket (a held step going on, 3.4.0; a review's
    /// send-back is the review's own): all of it, or (`false`) none, as [`StepWrite`] says. A
    /// task put aside (5.1.3) moves no step until it is brought back (18992 5.1 r1 L3). `true`
    /// with no such step there: it waits for its tester ([`FlowDb::tester_waits_open`]).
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

    // ---- FLOW 2.1: rulebooks and a project's ai_lang (version 7) ----

    /// A rulebook, or none.
    pub fn rulebook(&self, id: &str) -> Result<Option<RulebookRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            "SELECT id, name, builtin, at FROM rulebooks WHERE id = ?1",
            params![id],
            |r| {
                Ok(RulebookRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    builtin: r.get::<_, i64>(2)? != 0,
                    at: r.get(3)?,
                })
            },
        )
        .optional()?)
    }

    /// A version of a rulebook (`version`; none: the latest), or none.
    pub fn rulebook_version(
        &self,
        rulebook: &str,
        version: Option<i64>,
    ) -> Result<Option<RulebookVersion>> {
        let c = self.read()?;
        Ok(version_in(&c, rulebook, version)?)
    }

    /// A version by its id ([`version_id`]), or none.
    pub fn version_by_id(&self, id: &str) -> Result<Option<RulebookVersion>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{VERSION_SELECT} WHERE id = ?1"),
            params![id],
            version_from,
        )
        .optional()?)
    }

    /// A rulebook's next version, only if `base_version` is still its latest (else
    /// `RulebookStale` with the latest): reading the latest, comparing and writing latest + 1
    /// are one IMMEDIATE transaction (18992 L1), and (rulebook, version) is the primary key, so
    /// two pages sending the same base never both write. The SHA-256 is of the text kept.
    /// 還原預設 copies version 1's text; 取消還原 the text of the version before the latest,
    /// only when the latest is a 還原預設 (else `NothingToUndo`). `journaled` 0.
    pub fn add_version(
        &self,
        v: NewVersion,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&RulebookVersion) -> String + Send + 'static,
    ) -> Result<Wrote<RulebookVersion>> {
        self.add_version_checked(v, None, key, keep, answer)
    }

    /// [`FlowDb::add_version`] with `check` (FLOW 2.2 §2, aeb5c r2 L1): asked in the same
    /// transaction, on what it read and the new cells' text, for the rows to add with the
    /// version (the 補審 confirmed), or a refusal (the count changed since the page asked).
    pub fn add_version_checked(
        &self,
        v: NewVersion,
        check: Option<VersionCheck>,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&RulebookVersion) -> String + Send + 'static,
    ) -> Result<Wrote<RulebookVersion>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(latest) = version_in(&tx, &v.rulebook, None)? else {
                return refused(tx, &key, keep, FlowRefused::RulebookMissing);
            };
            if latest.version != v.base_version {
                return refused(tx, &key, keep, FlowRefused::RulebookStale(latest.version));
            }
            let (text, note) = match v.cells {
                CellsFrom::Given(text) => (text, NOTE_EDIT),
                CellsFrom::Default => match version_in(&tx, &v.rulebook, Some(1))? {
                    Some(first) => (first.cells_json, NOTE_RESTORE),
                    None => return refused(tx, &key, keep, FlowRefused::RulebookMissing),
                },
                CellsFrom::UndoDefault => {
                    let before = if latest.note == NOTE_RESTORE {
                        version_in(&tx, &v.rulebook, Some(latest.version - 1))?
                    } else {
                        None
                    };
                    match before {
                        Some(b) => (b.cells_json, NOTE_UNDO),
                        None => return refused(tx, &key, keep, FlowRefused::NothingToUndo),
                    }
                }
            };
            let more = match check {
                None => Vec::new(),
                Some(check) => match check(&snapshot_in(&tx)?, &text) {
                    Ok(rows) => rows,
                    Err(why) => return refused(tx, &key, keep, why),
                },
            };
            let row = version_row(&v.rulebook, latest.version + 1, text, &v.by, &key.at, note);
            insert_version(&tx, &row, false)?;
            for r in &more {
                insert_row8(&tx, r)?;
            }
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    // ---- FLOW 2.3: where a graph's cells are put (version 17) ----

    /// Save a layout of a rulebook's graph (FLOW 2.3 做法 §6; 18992 r1 L2): only for the
    /// rulebook's latest version, read in the same IMMEDIATE transaction (else 409
    /// `layout_version_stale` with the latest; `RulebookMissing` for none). A new row, the
    /// version's next `#n`; nothing of the rulebook changes. The caller checked the positions.
    pub fn put_layout(
        &self,
        l: NewLayout,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&LayoutRow) -> String + Send + 'static,
    ) -> Result<Wrote<LayoutRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(rulebook) = l.graph_ref.strip_prefix("rulebook:") else {
                return refused(tx, &key, keep, FlowRefused::RulebookMissing);
            };
            let Some(latest) = version_in(&tx, rulebook, None)? else {
                return refused(tx, &key, keep, FlowRefused::RulebookMissing);
            };
            if latest.version != l.version {
                return refused(tx, &key, keep, layout_stale(latest.version));
            }
            let n: i64 = tx.query_row(
                "SELECT COUNT(*) FROM graph_layouts WHERE graph_ref = ?1 AND version = ?2",
                params![l.graph_ref, l.version],
                |r| r.get(0),
            )?;
            let row = LayoutRow {
                id: format!("{}@{}#{}", l.graph_ref, l.version, n + 1),
                graph_ref: l.graph_ref,
                version: l.version,
                mode: l.mode,
                positions_json: positions_json(&l.positions),
                by: l.by,
                at: key.at.clone(),
            };
            tx.execute(
                "INSERT INTO graph_layouts (id, graph_ref, version, mode, positions_json, by, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    row.id,
                    row.graph_ref,
                    row.version,
                    row.mode,
                    row.positions_json,
                    row.by,
                    row.at
                ],
            )?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// The layout in force for `version` of a graph (18992 r1 L2): the latest row of the
    /// nearest version at or before it that has one, or none. The caller carries its positions
    /// to this version's cells by key (`aib_core::graph::carry`); nothing is written.
    pub fn layout_for(&self, graph_ref: &str, version: i64) -> Result<Option<LayoutRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!(
                "{LAYOUT_SELECT} WHERE graph_ref = ?1 AND version <= ?2 \
                 ORDER BY version DESC, rowid DESC LIMIT 1"
            ),
            params![graph_ref, version],
            layout_from,
        )
        .optional()?)
    }

    /// Every row of a graph's layouts, oldest first (tests and the audit).
    pub fn layouts_of(&self, graph_ref: &str) -> Result<Vec<LayoutRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{LAYOUT_SELECT} WHERE graph_ref = ?1 ORDER BY rowid"
        ))?;
        let rows = st
            .query_map(params![graph_ref], layout_from)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Set a project's ai_lang (a new row; the caller checked the word). `journaled` 0.
    pub fn set_ai_lang(
        &self,
        s: SettingRow,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&SettingRow) -> String + Send + 'static,
    ) -> Result<Wrote<SettingRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if project_in(&tx, &s.project)?.is_none() {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            }
            tx.execute(
                "INSERT INTO dev_flow_settings (id, project, ai_lang, by, at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![s.id, s.project, s.ai_lang, s.by, s.at],
            )?;
            keep_in(&tx, &key, &answer(&s))?;
            tx.commit()?;
            Ok(Wrote::New(s))
        })
    }

    /// The project's ai_lang in force: its latest row (none: never set, the reader's default).
    pub fn ai_lang(&self, project: &str) -> Result<Option<SettingRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{SETTING_SELECT} WHERE project = ?1 ORDER BY rowid DESC LIMIT 1"),
            params![project],
            setting_from,
        )
        .optional()?)
    }

    /// One ai_lang row by its id, or none.
    pub fn setting(&self, id: &str) -> Result<Option<SettingRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{SETTING_SELECT} WHERE id = ?1"),
            params![id],
            setting_from,
        )
        .optional()?)
    }

    // ---- FLOW 2.2: which rulebook an item follows, and what changing it asks (version 8) ----

    /// What 2.2's choices are made on, read now (a read: a dry run, a step being planned).
    pub fn snapshot(&self) -> Result<Snapshot> {
        let c = self.read()?;
        Ok(snapshot_in(&c)?)
    }

    /// [`Snapshot::aside`] alone.
    pub fn aside_now(&self) -> Result<BTreeSet<String>> {
        let c = self.read()?;
        Ok(aside_now_in(&c)?)
    }

    /// 2.2's acts (指定, 另加規章, 新增, 改名, 刪掉, 取消刪除): `plan` is asked on what one
    /// IMMEDIATE transaction reads (aeb5c r2 L1: the 補審 counted again there) for the rows to
    /// add, or a refusal; the rows and the request are written in that transaction. The same key
    /// and body again: the first answer, `plan` not asked.
    pub fn plan_write(
        &self,
        key: ReqKey,
        keep: Keep,
        plan: impl FnOnce(&Snapshot) -> Planned + Send + 'static,
        answer: impl FnOnce(&[Row8]) -> String + Send + 'static,
    ) -> Result<Wrote<Vec<Row8>>> {
        self.plan_write_own(key, keep, move |snap, _| plan(snap), answer)
    }

    /// [`FlowDb::plan_write`] whose plan is asked on the person's own cells too, each one's latest
    /// version, read in the same transaction (2.1.5: a rulebook added with the cells it uses).
    pub fn plan_write_own(
        &self,
        key: ReqKey,
        keep: Keep,
        plan: impl FnOnce(&Snapshot, &[custom::CustomVersionRow]) -> Planned + Send + 'static,
        answer: impl FnOnce(&[Row8]) -> String + Send + 'static,
    ) -> Result<Wrote<Vec<Row8>>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let snap = snapshot_in(&tx)?;
            let own = custom::latest_all_in(&tx)?;
            let rows = match plan(&snap, &own) {
                Ok(rows) => rows,
                Err(why) => return refused(tx, &key, keep, why),
            };
            for r in &rows {
                insert_row8(&tx, r)?;
            }
            keep_in(&tx, &key, &answer(&rows))?;
            tx.commit()?;
            Ok(Wrote::New(rows))
        })
    }

    /// One `rulebook_assigns` row by its id (its event), or none.
    pub fn assign_row(&self, id: &str) -> Result<Option<AssignRow>> {
        let c = self.read()?;
        let sql = format!("{ASSIGN_SELECT} WHERE id = ?1");
        Ok(c.query_row(&sql, params![id], assign_from).optional()?)
    }

    /// One `rulebook_names` row by its id, or none.
    pub fn name_row(&self, id: &str) -> Result<Option<NameRow>> {
        let c = self.read()?;
        let sql = format!("{NAME_SELECT} WHERE id = ?1");
        Ok(c.query_row(&sql, params![id], name_from).optional()?)
    }

    /// One `rulebook_marks` row by its id, or none.
    pub fn rb_mark_row(&self, id: &str) -> Result<Option<MarkRow>> {
        let c = self.read()?;
        let sql = format!("{RB_MARK_SELECT} WHERE id = ?1");
        Ok(c.query_row(&sql, params![id], rb_mark_from).optional()?)
    }

    /// The ai_lang a step's words were made in (none: a step before version 8).
    pub fn step_lang(&self, step: &str) -> Result<Option<String>> {
        let c = self.read()?;
        Ok(c.query_row(
            "SELECT ai_lang FROM step_langs WHERE step = ?1",
            params![step],
            |r| r.get(0),
        )
        .optional()?)
    }

    /// Whether a small item's review was sent with the step `step` (the step that took its task
    /// to that review, 18992 L1): 驗收 waits for it (18992 L3, aeb5c N2).
    pub fn called_at(&self, step: &str) -> Result<bool> {
        let c = self.read()?;
        let sent: Option<i64> = c
            .query_row(
                "SELECT 1 FROM review_calls WHERE step = ?1",
                params![step],
                |r| r.get(0),
            )
            .optional()?;
        Ok(sent.is_some())
    }

    /// The review calls of a small item (`unit`) sent, in order: (cell, round).
    pub fn review_calls(&self, unit: &str) -> Result<Vec<(String, String)>> {
        let c = self.read()?;
        let mut st =
            c.prepare("SELECT cell, round FROM review_calls WHERE unit = ?1 ORDER BY rowid")?;
        let rows = st.query_map(params![unit], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ---- FLOW 3.2.3: 回頭看 (version 9, V_LOOKBACKS) ----

    /// Write a 回頭看單 (FLOW 3.2.3, version [`V_LOOKBACKS`]) and the answer kept under its
    /// request's key in one transaction (`journaled` 0). The same key and body again: the first
    /// answer (a `partial` one too), nothing written; another body: `Conflict`.
    pub fn add_lookback(
        &self,
        row: LookbackRow,
        acks: Vec<notes::NoteAck>,
        key: ReqKey,
        answer: impl FnOnce(&LookbackRow) -> String + Send + 'static,
    ) -> Result<Wrote<LookbackRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            tx.execute(
                "INSERT INTO lookbacks (id, task, run, who, done_pct, others_now_json,
                    others_moved_json, unread_ids_json, adjust, suggestions_json, no_suggestions,
                    read_json, closed_ids_json, failed_ids_json, status, summary, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                    ?17)",
                params![
                    row.id,
                    row.task,
                    row.run,
                    row.who,
                    row.done_pct,
                    row.others_now_json,
                    row.others_moved_json,
                    row.unread_ids_json,
                    row.adjust,
                    row.suggestions_json,
                    i64::from(row.no_suggestions),
                    row.read_json,
                    row.closed_ids_json,
                    row.failed_ids_json,
                    row.status,
                    row.summary,
                    row.at
                ],
            )?;
            for a in &acks {
                notes::ack_in(&tx, a)?;
            }
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// A 回頭看單 by its id.
    pub fn lookback(&self, id: &str) -> Result<Option<LookbackRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{LOOKBACK_SELECT} WHERE id = ?1"),
            params![id],
            lookback_from,
        )
        .optional()?)
    }

    /// A task's 回頭看單, in the order handed in (`partial` and `ok` both).
    pub fn lookbacks_of(&self, task: &str) -> Result<Vec<LookbackRow>> {
        let c = self.read()?;
        Ok(lookbacks_where(&c, "task", task)?)
    }

    /// Every 回頭看單 `who` handed in, in the order handed in.
    pub fn lookbacks_by(&self, who: &str) -> Result<Vec<LookbackRow>> {
        let c = self.read()?;
        Ok(lookbacks_where(&c, "who", who)?)
    }

    // ---- FLOW 4.1: the talk, its points and the draft (version V_DRAFTS) ----

    /// The project's talk in force (its last row), if it has one.
    pub fn talk(&self, project: &str) -> Result<Option<TalkRow>> {
        let c = self.read()?;
        Ok(talk_in(&c, project)?)
    }

    /// The talk in force whose thread is `thread_id`, if a project has one.
    pub fn talk_in_thread(&self, thread_id: &str) -> Result<Option<TalkRow>> {
        let c = self.read()?;
        let last = c
            .query_row(
                &format!("{TALK_SELECT} WHERE thread_id = ?1 ORDER BY rowid DESC LIMIT 1"),
                params![thread_id],
                talk_from,
            )
            .optional()?;
        Ok(last)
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
        let mut st = c.prepare(&format!(
            "{DRAFT_SELECT} WHERE d.project = ?1 ORDER BY d.version"
        ))?;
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

    /// Whether a claim was filed in `project`: from then on it is not broken down again.
    pub fn started(&self, project: &str) -> Result<bool> {
        let c = self.read()?;
        Ok(started_in(&c, project)?)
    }

    /// Write a breakdown as the project's next version (1, 2, …) in one transaction with its
    /// items, their lines and marks, its 要先有 and the request (18992 r1 L2: all of it or none
    /// of it; one row, so one event). A project with a claim filed is `AlreadyStarted` (重拆 is
    /// closed); an item keyed as one of the latest version whose 怎麼試 the person confirmed
    /// keeps that 怎麼試 (`TestsLocked` with the key else) and its lock, `hash` of the text as
    /// written. The breaker and draft aibd checked are read again here (afb95 REVIEW ef01b0ff7
    /// L1): another breaker since is `BreakerChanged`, another or an unconfirmed latest draft
    /// `DraftChanged`, nothing written. Whether the breaker is in the thread now is the message
    /// library's, a file of its own: aibd checks that before, not in this transaction. The
    /// tree_rev moves on.
    pub fn submit_breakdown(
        &self,
        b: NewBreakdown,
        key: ReqKey,
        keep: Keep,
        hash: TestsHash,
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
            // afb95 L1: the breaker and the draft aibd checked, as they are in this write
            let named = breaker_in(&tx, &b.project)?;
            let seat = match &named {
                Some(r) => Some(r.breaker.clone()),
                None => talk_in(&tx, &b.project)?.map(|t| t.collector),
            };
            let row_now = named.map(|r| r.id);
            if row_now != b.breaker_row || seat.as_deref() != Some(b.who.as_str()) {
                return refused(tx, &key, keep, FlowRefused::BreakerChanged);
            }
            let draft = draft_in(&tx, &b.project, b.draft_version)?;
            let confirmed = draft.is_some_and(|d| d.lock.is_some());
            if last_version_in(&tx, &b.project)? != b.draft_version || !confirmed {
                return refused(tx, &key, keep, FlowRefused::DraftChanged);
            }
            let latest = latest_split_in(&tx, &b.project)?;
            // 第 2 條: 怎麼試 the person confirmed is not the AI's to change
            let mut locks: Vec<(String, String)> = Vec::new();
            for it in &b.items {
                let lock = locked_by_key_in(&tx, &b.project, latest, &it.key, hash)?;
                if let Some(text) = lock {
                    if test_lines(&text) != test_lines(&it.how_to_test) {
                        let why = FlowRefused::TestsLocked(it.key.clone());
                        return refused(tx, &key, keep, why);
                    }
                    // the lock goes on with the text as this version writes it (N2)
                    let written = test_lines(&it.how_to_test).join("\n");
                    locks.push((it.id.clone(), hash(&written)));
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

    /// 先不做 (5.1.3) at what was read ([`DeferAt`]; else `TreeStale` or `Stale`): the item and all
    /// under it go aside; each item above whose every child is then aside goes too, as the flow's
    /// own ([`BY_FLOW`], [`WHY_ALL_TASKS`]); a broken-down tree keeps one major item
    /// (`LastMajor`, nothing written, aeb5c r1 L1). A row each with the parent and place it had,
    /// and the spans `d.close` ends, in one transaction (18992 r1 L3; a span no longer running:
    /// `StepMoved`, nothing written). The item's step and work stay as they are. A place the
    /// tasks put aside hold in a 3.4 queue (waiting or with the turn) goes in the same
    /// transaction (18992 r1 L3): `release` reads the queue as it is in it and says the rows to
    /// write (aibd's release rows); 加回來 joins nothing again.
    pub fn defer_item(
        &self,
        d: DeferAct,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&[DeferRow]) -> String + Send + 'static,
        release: impl FnOnce(&[QueueRow]) -> Vec<QueueRow> + Send + 'static,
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
            let stale = match d.at {
                DeferAt::Tree(r) if r != project.tree_rev => {
                    Some(FlowRefused::TreeStale(project.tree_rev))
                }
                DeferAt::Item(r) if r != item.rev => Some(FlowRefused::Stale(item.rev)),
                _ => None,
            };
            if let Some(why) = stale {
                return refused(tx, &key, keep, why);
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
                // by the older way too: above it and the last major are counted the same
                if i.skip_at.is_some() || deferred_in(&tx, &i.id)?.is_some() {
                    aside.push(i.id.clone());
                }
            }
            let split = latest_split_in(&tx, &item.project)?.is_some();
            let Some(plan) = defer_plan(&now, &aside, &item.id, split) else {
                return refused(tx, &key, keep, FlowRefused::LastMajor);
            };
            // 18992 REVIEW 5.1 碼 L1: a span opened under the item since aibd read the running
            // ones would go on running on a task put aside; the page reads again, asks again
            if open_unplanned_in(&tx, &d.runs, &d.close)? {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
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
            // 18992 r1 L3: its queue places go with the spans, read and written in this one
            for q in release(&queue_rows_in(&tx)?) {
                insert_queue_row(&tx, &q)?;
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
    /// (bring that one back first) and nothing is written. One put aside by `skip_at` (the way
    /// before 3.3.8) comes back the same way, where it is (afb95 on f89aa58c6 M1).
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
            let skipped = item.skip_at.is_some();
            let first = match deferred_in(&tx, &item.id)? {
                Some(was) => was,
                None if skipped => {
                    let sibs = current_siblings_of(&now, item.parent.as_deref());
                    DeferRow {
                        id: String::new(),
                        project: item.project.clone(),
                        item: item.id.clone(),
                        action: DEFER.to_owned(),
                        reason: None,
                        parent: item.parent.clone(),
                        position: place_of(&sibs, &item.id),
                        who: d.who.clone(),
                        at: key.at.clone(),
                    }
                }
                None => return refused(tx, &key, keep, FlowRefused::NotDeferred),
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
                let above = now.iter().find(|i| i.id == p);
                if above.is_some_and(|i| i.skip_at.is_some()) {
                    return refused(tx, &key, keep, FlowRefused::ParentDeferred);
                }
                up = above.and_then(|i| i.parent.clone());
            }
            if skipped {
                tx.execute(
                    "UPDATE items SET skip_at = NULL, skip_why = NULL, rev = rev + 1 WHERE id = ?1",
                    params![item.id],
                )?;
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
                let parent = now
                    .iter()
                    .find(|i| i.id == was.item)
                    .and_then(|i| i.parent.clone());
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
                let tree: Vec<(String, Option<String>)> = now
                    .iter()
                    .map(|i| (i.id.clone(), i.parent.clone()))
                    .collect();
                if let Some(round) = needs_round(&tree, &edges) {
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
        answer: impl FnOnce(&ItemMark) -> String + Send + 'static,
    ) -> Result<Wrote<ItemMark>> {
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
            let row = ItemMark {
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
        let marks: Vec<ItemMark> = {
            let mut st = tx.prepare(
                "SELECT m.item, m.kind, m.value, m.at FROM item_marks m
                   JOIN items i ON i.id = m.item WHERE i.project = ?1 ORDER BY m.rowid",
            )?;
            let rows = st.query_map(params![project], |r| {
                Ok(ItemMark {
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
            let mut st =
                tx.prepare(&format!("{DEFER_SELECT} WHERE project = ?1 ORDER BY rowid"))?;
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
            broken: layers::broken_in(&tx)?,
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

impl FlowDb {
    // ---- 乙段 3.4 其餘 (version V_RESOURCE_MORE): queues, bypasses, coordinators, cleanups ----

    /// Every queue event, in the order written: the queues are worked out from these.
    pub fn queue_events(&self) -> Result<Vec<QueueRow>> {
        let c = self.read()?;
        Ok(queue_rows_in(&c)?)
    }

    /// Add `rows` in one transaction, only while the last queue event is still `after` (the id
    /// the caller worked the queue out from; none: there was none). `false`: another write came
    /// first, nothing written (the caller works it out again).
    pub fn add_queue_events(&self, rows: Vec<QueueRow>, after: Option<String>) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if last_queue_id_in(&tx)? != after {
                return Ok(false);
            }
            for row in &rows {
                insert_queue_row(&tx, row)?;
            }
            tx.commit()?;
            Ok(true)
        })
    }

    /// 3.4.5 (afb95 r1 N2): a let_go checked and written in one transaction of the writer: the
    /// coordinator list, the row `held` names and the queue are read in it ([`LetGoSeen`]),
    /// `decide` says the row to write (or why not, written nothing), and the row is written in
    /// the same transaction. Nothing another write does can land between the check and the
    /// write.
    pub fn let_go_in_one<T: Send + 'static>(
        &self,
        held: String,
        decide: impl FnOnce(&LetGoSeen) -> LetGoOut<T> + Send + 'static,
    ) -> Result<LetGoOut<T>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let seen = let_go_seen_in(&tx, &held)?;
            let out = match decide(&seen) {
                Ok(out) => out,
                Err(no) => return Ok(Err(no)),
            };
            insert_queue_row(&tx, &out.0)?;
            tx.commit()?;
            Ok(Ok(out))
        })
    }

    /// What a let_go would read, on a read connection of its own (outside any write: for a
    /// look, never for the check a let_go writes on, which is [`FlowDb::let_go_in_one`]'s).
    pub fn let_go_seen(&self, held: String) -> Result<LetGoSeen> {
        let c = self.read()?;
        Ok(let_go_seen_in(&c, &held)?)
    }

    /// Keep one bypass: a class id, the seat, its task if it has one; no command text.
    pub fn add_bypass(&self, b: BypassRow) -> Result<()> {
        self.write(move |c| {
            c.execute(
                "INSERT INTO queue_bypass (id, seat, class, task, at_ms, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![b.id, b.seat, b.class, b.task, b.at_ms, b.at],
            )?;
            Ok(())
        })
    }

    /// The last `limit` bypasses, newest first.
    pub fn bypasses(&self, limit: u32) -> Result<Vec<BypassRow>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT id, seat, class, task, at_ms, at FROM queue_bypass
             ORDER BY rowid DESC LIMIT ?1",
        )?;
        let rows = st.query_map(params![limit], |r| {
            Ok(BypassRow {
                id: r.get(0)?,
                seat: r.get(1)?,
                class: r.get(2)?,
                task: r.get(3)?,
                at_ms: r.get(4)?,
                at: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The coordinator seats in force: the last list the person set (none set: empty).
    pub fn coordinators(&self) -> Result<Vec<String>> {
        let c = self.read()?;
        Ok(coordinators_in(&c)?)
    }

    /// A new coordinator list (`seats` comma-joined by the caller), as a new row.
    pub fn set_coordinators(
        &self,
        id: String,
        seats: Vec<String>,
        by: String,
        at: String,
    ) -> Result<()> {
        self.write(move |c| {
            c.execute(
                "INSERT INTO coordinators (id, seats, set_by, at) VALUES (?1, ?2, ?3, ?4)",
                params![id, seats.join(","), by, at],
            )?;
            Ok(())
        })
    }

    /// Whether `seat` is named now (to write or review) on any item: a seat of the flow.
    pub fn seat_named(&self, seat: &str) -> Result<bool> {
        let c = self.read()?;
        let n: Option<i64> = c
            .query_row(
                "SELECT 1 FROM item_roles r
                 WHERE r.seat = ?1 AND r.active = 1
                   AND r.rowid = (SELECT MAX(last.rowid) FROM item_roles last
                                  WHERE last.item = r.item AND last.role = r.role
                                    AND last.seat = r.seat)
                 LIMIT 1",
                params![seat],
                |r| r.get(0),
            )
            .optional()?;
        Ok(n.is_some())
    }

    /// Keep a list of what may be cleaned.
    pub fn add_clean_list(&self, list: CleanListRow) -> Result<()> {
        self.write(move |c| {
            c.execute(
                "INSERT INTO cleanup_lists (id, seat, root, root_dev, root_ino, entries, at_ms, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    list.id,
                    list.seat,
                    list.root,
                    list.root_dev,
                    list.root_ino,
                    list.entries,
                    list.at_ms,
                    list.at
                ],
            )?;
            Ok(())
        })
    }

    /// The list `id`, as aibd kept it.
    pub fn clean_list(&self, id: &str) -> Result<Option<CleanListRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            "SELECT id, seat, root, root_dev, root_ino, entries, at_ms, at FROM cleanup_lists
             WHERE id = ?1",
            params![id],
            |r| {
                Ok(CleanListRow {
                    id: r.get(0)?,
                    seat: r.get(1)?,
                    root: r.get(2)?,
                    root_dev: r.get(3)?,
                    root_ino: r.get(4)?,
                    entries: r.get(5)?,
                    at_ms: r.get(6)?,
                    at: r.get(7)?,
                })
            },
        )
        .optional()?)
    }

    /// Keep what one confirm deleted or left, in one transaction.
    pub fn add_cleanups(&self, rows: Vec<CleanupRow>) -> Result<()> {
        self.write(move |c| {
            let tx = c.transaction()?;
            for r in &rows {
                tx.execute(
                    "INSERT INTO cleanups (id, list, seat, name, bytes, result, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![r.id, r.list, r.seat, r.name, r.bytes, r.result, r.at],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// What the confirms of list `list` did, in the order written.
    pub fn cleanups_of(&self, list: &str) -> Result<Vec<CleanupRow>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT id, list, seat, name, bytes, result, at FROM cleanups WHERE list = ?1
             ORDER BY rowid",
        )?;
        let rows = st.query_map(params![list], |r| {
            Ok(CleanupRow {
                id: r.get(0)?,
                list: r.get(1)?,
                seat: r.get(2)?,
                name: r.get(3)?,
                bytes: r.get(4)?,
                result: r.get(5)?,
                at: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ---- FLOW 乙段 6.3: after-merge cleanup (version V_CLEAN_DUE) ----

    /// Keep one listing of a seat's copy (a claim's or a done's).
    pub fn add_worktree_list(&self, row: WorktreeListRow) -> Result<()> {
        self.write(move |c| {
            c.execute(
                "INSERT INTO worktree_lists (id, item, ticket, seat, kind, list_json, sha256, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    row.id,
                    row.item,
                    row.ticket,
                    row.seat,
                    row.kind,
                    row.list_json,
                    row.sha256,
                    row.at
                ],
            )?;
            Ok(())
        })
    }

    /// The listings of the copies of `items`, in the order written.
    pub fn worktree_lists(&self, items: &[String]) -> Result<Vec<WorktreeListRow>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT id, item, ticket, seat, kind, list_json, sha256, at FROM worktree_lists
             WHERE item = ?1 ORDER BY rowid",
        )?;
        let mut out = Vec::new();
        for item in items {
            let rows = st.query_map(params![item], |r| {
                Ok(WorktreeListRow {
                    id: r.get(0)?,
                    item: r.get(1)?,
                    ticket: r.get(2)?,
                    seat: r.get(3)?,
                    kind: r.get(4)?,
                    list_json: r.get(5)?,
                    sha256: r.get(6)?,
                    at: r.get(7)?,
                })
            })?;
            out.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok(out)
    }

    /// Keep what happened to an item (`merged`, `listed`).
    pub fn add_after_mark(&self, row: AfterMarkRow) -> Result<()> {
        self.write(move |c| {
            insert_after_mark(c, &row)?;
            Ok(())
        })
    }

    /// [`FlowDb::add_after_mark`], once: `false` when the item has one of that kind written at
    /// `since` or later, looked at in the write's own transaction (2.4.5 B, 18992 碼 L3: 合回
    /// pressed twice at a time is one mark).
    pub fn add_after_mark_once(&self, row: AfterMarkRow, since: &str) -> Result<bool> {
        let since = since.to_owned();
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let had: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM afterclean_marks
                               WHERE item = ?1 AND kind = ?2 AND at >= ?3)",
                params![row.item, row.kind, since],
                |r| r.get(0),
            )?;
            if had {
                return Ok(false);
            }
            insert_after_mark(&tx, &row)?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// Every mark of every item, in the order written (the timer reads them at once).
    pub fn after_marks(&self) -> Result<Vec<AfterMarkRow>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT id, item, kind, ref, at_ms, at FROM afterclean_marks ORDER BY rowid",
        )?;
        let rows = st.query_map([], after_mark_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// When the person accepted `item` (the latest 對 on it or its own tasks), while it stands
    /// accepted ([`done_in`]); none otherwise. A 不對 after it makes it not accepted again.
    pub fn accepted_at(&self, item: &str) -> Result<Option<String>> {
        let c = self.read()?;
        if !done_in(&c, item)? {
            return Ok(None);
        }
        let at: Option<String> = c.query_row(
            "SELECT MAX(t.at) FROM tickets t
             WHERE t.kind = ?2
               AND (t.item = ?1 OR t.item IN (SELECT id FROM items WHERE parent = ?1))
               AND CASE WHEN json_valid(t.body) THEN json_extract(t.body, '$.verdict') END = ?3",
            params![item, TicketKind::Verdict.as_str(), VERDICT_PASS],
            |r| r.get(0),
        )?;
        Ok(at)
    }

    /// One confirm of the after-merge list `list` (afb95 N2 of 3.4: a list is confirmed once):
    /// `false` and nothing written when it was confirmed before.
    pub fn after_confirm(&self, list: &str, w: AfterConfirm) -> Result<bool> {
        let list = list.to_owned();
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let used: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM afterclean_marks WHERE kind = ?1 AND ref = ?2
                     UNION ALL SELECT 1 FROM cleanups WHERE list = ?2 LIMIT 1",
                    params![MARK_CONFIRMED, list],
                    |r| r.get(0),
                )
                .optional()?;
            if used.is_some() {
                return Ok(false);
            }
            for f in &w.files {
                tx.execute(
                    "INSERT INTO file_trash (id, item, list, seat, trash_name, orig_path, size,
                                             sha256, at_ms, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        f.id,
                        f.item,
                        f.list,
                        f.seat,
                        f.trash_name,
                        f.orig_path,
                        f.size,
                        f.sha256,
                        f.at_ms,
                        f.at
                    ],
                )?;
            }
            for b in &w.branches {
                tx.execute(
                    "INSERT INTO branch_trash (id, item, list, seat, branch, sha, at_ms, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![b.id, b.item, b.list, b.seat, b.branch, b.sha, b.at_ms, b.at],
                )?;
            }
            for r in &w.cleanups {
                insert_cleanup(&tx, r)?;
            }
            insert_after_mark(&tx, &w.mark)?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// The files and branches waiting (no end yet), in the order written.
    pub fn trash_waiting(&self) -> Result<(Vec<FileTrashRow>, Vec<BranchTrashRow>)> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("{FILE_TRASH_SELECT} {NOT_ENDED} ORDER BY rowid"))?;
        let files = st.query_map([], file_trash_from)?;
        let files = files.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut st = c.prepare(&format!("{BRANCH_TRASH_SELECT} {NOT_ENDED} ORDER BY rowid"))?;
        let branches = st.query_map([], branch_trash_from)?;
        let branches = branches.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((files, branches))
    }

    /// One file moved into the trash, by its id.
    pub fn file_trash(&self, id: &str) -> Result<Option<FileTrashRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{FILE_TRASH_SELECT} WHERE id = ?1"),
            params![id],
            file_trash_from,
        )
        .optional()?)
    }

    /// One branch waiting, by its id.
    pub fn branch_trash(&self, id: &str) -> Result<Option<BranchTrashRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{BRANCH_TRASH_SELECT} WHERE id = ?1"),
            params![id],
            branch_trash_from,
        )
        .optional()?)
    }

    /// How the trash rows ended, in the order written.
    pub fn trash_ends(&self) -> Result<Vec<TrashEndRow>> {
        let c = self.read()?;
        let mut st =
            c.prepare("SELECT id, trash_row, result, why, at FROM trash_ends ORDER BY rowid")?;
        let rows = st.query_map([], |r| {
            Ok(TrashEndRow {
                id: r.get(0)?,
                row: r.get(1)?,
                result: r.get(2)?,
                why: r.get(3)?,
                at: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// End a trash row once, with its line in the cleanup log: `false` and nothing written when
    /// it ended before (a restore and the seven days meeting: the first one stands).
    pub fn end_trash(&self, end: TrashEndRow, log: CleanupRow) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let ended: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM trash_ends WHERE trash_row = ?1",
                    params![end.row],
                    |r| r.get(0),
                )
                .optional()?;
            if ended.is_some() {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO trash_ends (id, trash_row, result, why, at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![end.id, end.row, end.result, end.why, end.at],
            )?;
            insert_cleanup(&tx, &log)?;
            tx.commit()?;
            Ok(true)
        })
    }

    // ---- FLOW 乙段 2.5: 遇事不決, a council (version V_COUNCIL) ----

    /// Open a council: its row and its members in one transaction.
    pub fn open_council(&self, c: CouncilRow, members: Vec<CouncilMemberRow>) -> Result<()> {
        self.write(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute(
                "INSERT INTO councils (id, project, item, cell, station, settings_json, by,
                                       opened_ms, opened_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    c.id,
                    c.project,
                    c.item,
                    c.cell,
                    c.station,
                    c.settings_json,
                    c.by,
                    c.opened_ms,
                    c.opened_at
                ],
            )?;
            for m in &members {
                tx.execute(
                    "INSERT INTO council_members (id, council, member, kind, brand, excluded, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![m.id, m.council, m.member, m.kind, m.brand, m.excluded, m.at],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// One council with every row of it; none when there is no such council.
    pub fn council(&self, id: &str) -> Result<Option<CouncilRows>> {
        let c = self.read()?;
        Ok(council_rows_in(&c, id)?)
    }

    /// The councils of `project`, oldest first, each with its rows.
    pub fn councils_of(&self, project: &str) -> Result<Vec<CouncilRows>> {
        let c = self.read()?;
        let ids = council_ids_in(&c, "WHERE project = ?1", params![project])?;
        let mut out = Vec::new();
        for id in ids {
            if let Some(r) = council_rows_in(&c, &id)? {
                out.push(r);
            }
        }
        Ok(out)
    }

    /// The councils not over yet ([`CouncilRows::ended`]), oldest first (the timer reads them).
    pub fn councils_open(&self) -> Result<Vec<CouncilRows>> {
        let c = self.read()?;
        let where_open = format!(
            "WHERE id NOT IN (SELECT council FROM council_marks WHERE member = '' AND kind IN \
             ('{}', '{}', '{}', '{}', '{}'))",
            CN_ENDS[0], CN_ENDS[1], CN_ENDS[2], CN_ENDS[3], CN_ENDS[4]
        );
        let ids = council_ids_in(&c, &where_open, params![])?;
        let mut out = Vec::new();
        for id in ids {
            if let Some(r) = council_rows_in(&c, &id)? {
                out.push(r);
            }
        }
        Ok(out)
    }

    /// 18992 r1 L2: read the council and write what `decide` makes of it in one IMMEDIATE
    /// transaction, so an answer and the timer's `timed_out` (or a conclusion and
    /// `summarizer_failed`) never both land: whichever comes second reads the first. `decide`'s
    /// refusal (or no such council: [`COUNCIL_MISSING`]) writes nothing.
    pub fn council_apply<F>(&self, id: &str, decide: F) -> Result<CouncilApplied>
    where
        F: FnOnce(&CouncilRows) -> std::result::Result<CouncilWrite, &'static str> + Send + 'static,
    {
        let id = id.to_owned();
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let Some(rows) = council_rows_in(&tx, &id)? else {
                return Ok(Err(COUNCIL_MISSING));
            };
            let w = match decide(&rows) {
                Ok(w) => w,
                Err(code) => return Ok(Err(code)),
            };
            if w.is_empty() {
                return Ok(Ok(rows));
            }
            for a in &w.answers {
                tx.execute(
                    "INSERT INTO council_answers (id, council, member, text, words, at_ms, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![a.id, a.council, a.member, a.text, a.words, a.at_ms, a.at],
                )?;
            }
            for m in &w.marks {
                tx.execute(
                    "INSERT INTO council_marks (id, council, member, kind, by, at_ms, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![m.id, m.council, m.member, m.kind, m.by, m.at_ms, m.at],
                )?;
            }
            if let Some(k) = &w.conclusion {
                tx.execute(
                    "INSERT INTO council_conclusions (id, council, verdict, body_json, by, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![k.id, k.council, k.verdict, k.body_json, k.by, k.at],
                )?;
            }
            for s in &w.sends {
                tx.execute(
                    "INSERT INTO council_sends (id, council, member, brand, text, text_sha256,
                                                chars, est_usage, ticket, by, at_ms, at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        s.id,
                        s.council,
                        s.member,
                        s.brand,
                        s.text,
                        s.text_sha256,
                        s.chars,
                        s.est_usage,
                        s.ticket,
                        s.by,
                        s.at_ms,
                        s.at
                    ],
                )?;
            }
            let after = council_rows_in(&tx, &id)?;
            tx.commit()?;
            Ok(after.ok_or(COUNCIL_MISSING))
        })
    }

    /// Keep a named list of members: `false` and nothing written when its name (as 2.2 compares
    /// names) is taken.
    pub fn add_council_combo(&self, row: CouncilComboRow) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let taken: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM council_combos WHERE name_key = ?1",
                    params![row.name_key],
                    |r| r.get(0),
                )
                .optional()?;
            if taken.is_some() {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO council_combos (id, name, name_key, members_json, by, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    row.id,
                    row.name,
                    row.name_key,
                    row.members_json,
                    row.by,
                    row.at
                ],
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// Every named list of members, in the order kept.
    pub fn council_combos(&self) -> Result<Vec<CouncilComboRow>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT id, name, name_key, members_json, by, at FROM council_combos ORDER BY rowid",
        )?;
        let rows = st.query_map([], |r| {
            Ok(CouncilComboRow {
                id: r.get(0)?,
                name: r.get(1)?,
                name_key: r.get(2)?,
                members_json: r.get(3)?,
                by: r.get(4)?,
                at: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

// ---- FLOW 乙段 2.5: a council's rows (version V_COUNCIL) ----

fn council_ids_in<P: rusqlite::Params>(
    c: &Connection,
    filter: &str,
    p: P,
) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare(&format!("SELECT id FROM councils {filter} ORDER BY rowid"))?;
    let rows = st.query_map(p, |r| r.get::<_, String>(0))?;
    rows.collect()
}

/// Every row of council `id`, read on `c` (a transaction's own connection when it writes).
fn council_rows_in(c: &Connection, id: &str) -> rusqlite::Result<Option<CouncilRows>> {
    let council = c
        .query_row(
            "SELECT id, project, item, cell, station, settings_json, by, opened_ms, opened_at
             FROM councils WHERE id = ?1",
            params![id],
            |r| {
                Ok(CouncilRow {
                    id: r.get(0)?,
                    project: r.get(1)?,
                    item: r.get(2)?,
                    cell: r.get(3)?,
                    station: r.get(4)?,
                    settings_json: r.get(5)?,
                    by: r.get(6)?,
                    opened_ms: r.get(7)?,
                    opened_at: r.get(8)?,
                })
            },
        )
        .optional()?;
    let Some(council) = council else {
        return Ok(None);
    };
    let mut st = c.prepare(
        "SELECT id, council, member, kind, brand, excluded, at FROM council_members
         WHERE council = ?1 ORDER BY rowid",
    )?;
    let members = st
        .query_map(params![id], |r| {
            Ok(CouncilMemberRow {
                id: r.get(0)?,
                council: r.get(1)?,
                member: r.get(2)?,
                kind: r.get(3)?,
                brand: r.get(4)?,
                excluded: r.get(5)?,
                at: r.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut st = c.prepare(
        "SELECT id, council, member, text, words, at_ms, at FROM council_answers
         WHERE council = ?1 ORDER BY rowid",
    )?;
    let answers = st
        .query_map(params![id], |r| {
            Ok(CouncilAnswerRow {
                id: r.get(0)?,
                council: r.get(1)?,
                member: r.get(2)?,
                text: r.get(3)?,
                words: r.get(4)?,
                at_ms: r.get(5)?,
                at: r.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut st = c.prepare(
        "SELECT id, council, member, kind, by, at_ms, at FROM council_marks
         WHERE council = ?1 ORDER BY rowid",
    )?;
    let marks = st
        .query_map(params![id], |r| {
            Ok(CouncilMarkRow {
                id: r.get(0)?,
                council: r.get(1)?,
                member: r.get(2)?,
                kind: r.get(3)?,
                by: r.get(4)?,
                at_ms: r.get(5)?,
                at: r.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let conclusion = c
        .query_row(
            "SELECT id, council, verdict, body_json, by, at FROM council_conclusions
             WHERE council = ?1",
            params![id],
            |r| {
                Ok(CouncilConclusionRow {
                    id: r.get(0)?,
                    council: r.get(1)?,
                    verdict: r.get(2)?,
                    body_json: r.get(3)?,
                    by: r.get(4)?,
                    at: r.get(5)?,
                })
            },
        )
        .optional()?;
    let mut st = c.prepare(
        "SELECT id, council, member, brand, text, text_sha256, chars, est_usage, ticket, by,
                at_ms, at
         FROM council_sends WHERE council = ?1 ORDER BY rowid",
    )?;
    let sends = st
        .query_map(params![id], |r| {
            Ok(CouncilSendRow {
                id: r.get(0)?,
                council: r.get(1)?,
                member: r.get(2)?,
                brand: r.get(3)?,
                text: r.get(4)?,
                text_sha256: r.get(5)?,
                chars: r.get(6)?,
                est_usage: r.get(7)?,
                ticket: r.get(8)?,
                by: r.get(9)?,
                at_ms: r.get(10)?,
                at: r.get(11)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Some(CouncilRows {
        council,
        members,
        answers,
        marks,
        conclusion,
        sends,
    }))
}

const QUEUE_SELECT: &str = "SELECT id, kind, lane, host, project, task, seat, urgent, said, word, \
                            wrote_by, at_ms, at FROM queue_events";

fn queue_from(r: &Row<'_>) -> rusqlite::Result<QueueRow> {
    Ok(QueueRow {
        id: r.get(0)?,
        kind: r.get(1)?,
        lane: r.get(2)?,
        host: r.get(3)?,
        project: r.get(4)?,
        task: r.get(5)?,
        seat: r.get(6)?,
        urgent: r.get(7)?,
        said: r.get(8)?,
        word: r.get(9)?,
        wrote_by: r.get(10)?,
        at_ms: r.get(11)?,
        at: r.get(12)?,
    })
}

/// A coordinator list as it is kept (comma-joined), as seats.
fn seats_of(list: &str) -> Vec<String> {
    let seats = list.split(',').filter(|x| !x.is_empty());
    seats.map(str::to_owned).collect()
}

/// The coordinator list in force as `c` reads it.
fn coordinators_in(c: &Connection) -> rusqlite::Result<Vec<String>> {
    let seats: Option<String> = c
        .query_row(
            "SELECT seats FROM coordinators ORDER BY rowid DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(seats.map(|s| seats_of(&s)).unwrap_or_default())
}

/// A let_go's reads as `c` sees them ([`LetGoSeen`]).
fn let_go_seen_in(c: &Connection, held: &str) -> rusqlite::Result<LetGoSeen> {
    let rows = queue_rows_in(c)?;
    let named = rows.iter().find(|r| r.id == held).cloned();
    Ok(LetGoSeen {
        coordinators: coordinators_in(c)?,
        held: named,
        last: rows.last().map(|r| r.id.clone()),
        rows,
    })
}

fn insert_queue_row(c: &Connection, row: &QueueRow) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO queue_events (id, kind, lane, host, project, task, seat, urgent,
                                   said, word, wrote_by, at_ms, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            row.id,
            row.kind,
            row.lane,
            row.host,
            row.project,
            row.task,
            row.seat,
            row.urgent,
            row.said,
            row.word,
            row.wrote_by,
            row.at_ms,
            row.at
        ],
    )?;
    Ok(())
}

fn queue_rows_in(c: &Connection) -> rusqlite::Result<Vec<QueueRow>> {
    let mut st = c.prepare(&format!("{QUEUE_SELECT} ORDER BY rowid"))?;
    let rows = st.query_map([], queue_from)?;
    rows.collect()
}

fn last_queue_id_in(c: &Connection) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT id FROM queue_events ORDER BY rowid DESC LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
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
        .query_row("SELECT id FROM items WHERE id = ?1", params![item], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(Some(row))
}

fn insert_proposal(tx: &Transaction<'_>, r: &ProposalRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO proposals (id, rev, project, parent, name, how_to_test, who, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            r.id,
            r.rev,
            r.project,
            r.parent,
            r.name,
            r.how_to_test,
            r.who,
            r.at
        ],
    )
}

/// The person's latest verdict on an item, not a 你審 cell's, since its latest done.
const DONE_SQL: &str = "SELECT CASE WHEN json_valid(body) THEN json_extract(body, '$.verdict') END
             FROM tickets
             WHERE item = ?1 AND kind = ?2
               AND rowid > (SELECT COALESCE(MAX(rowid), 0) FROM tickets
                            WHERE item = ?1 AND kind = ?3)
               AND CASE WHEN json_valid(body) THEN json_type(body, ?4) END IS NULL
             ORDER BY rowid DESC LIMIT 1";

/// Whether the person accepted `item`: its last verdict, filed after its latest done ticket,
/// is 對; or every item under it not put aside is (at least one). A body that is not JSON is
/// no 對. A verdict that names a `cell` (a 你審 cell's 對 or 不對, FLOW 2.2) is not the 驗收
/// and is not read here, the rule `dev_flow_rulebook::accepted` reads (afb95 2.2 L1).
fn done_in(c: &Connection, item: &str) -> rusqlite::Result<bool> {
    let (verdict, done) = (TicketKind::Verdict.as_str(), TicketKind::Done.as_str());
    let said: Option<String> = c
        .query_row(DONE_SQL, params![item, verdict, done, "$.cell"], |r| {
            r.get::<_, Option<String>>(0)
        })
        .optional()?
        .flatten();
    if said.as_deref() == Some(VERDICT_PASS) {
        return Ok(true);
    }
    let mut kids: Vec<String> = Vec::new();
    let mut st = c.prepare("SELECT id FROM items WHERE parent = ?1 AND skip_at IS NULL")?;
    for id in st.query_map(params![item], |r| r.get::<_, String>(0))? {
        let id = id?;
        // put aside on the page is a row of `defers`, never `skip_at`
        if deferred_in(c, &id)?.is_none() {
            kids.push(id);
        }
    }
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

/// Why a task may not be proposed (or accepted) under `parent` now: not in the tree now (an
/// older breakdown's, 3.3.6), not a small item, put aside, or accepted already (3.3.5: back to
/// the discussion to add more).
fn proposable(c: &Connection, parent: &ItemRow) -> rusqlite::Result<Option<FlowRefused>> {
    let broken_down = latest_split_in(c, &parent.project)?.is_some();
    let now = current_items_in(c, &parent.project)?;
    if !now.iter().any(|i| i.id == parent.id) {
        return Ok(Some(FlowRefused::NotCurrent));
    }
    if layers::Layer::of(parent.level, broken_down) != Some(layers::Layer::Minor) {
        return Ok(Some(FlowRefused::NotSmallItem));
    }
    if parent.skip_at.is_some() {
        return Ok(Some(FlowRefused::AlreadySkipped));
    }
    if aside_in(c, &parent.id)? {
        return Ok(Some(FlowRefused::ItemDeferred));
    }
    if done_in(c, &parent.id)? {
        return Ok(Some(FlowRefused::ItemDone));
    }
    Ok(None)
}

impl FlowDb {
    /// Why a proposal under `parent` could not be accepted now, by the check its write makes
    /// ([`proposable`]); read before a window is asked for (aeb5c on 690b3721f M1).
    pub fn proposable_now(&self, parent: &str) -> Result<Option<FlowRefused>> {
        let c = self.read()?;
        let Some(parent) = item_in(&c, parent)? else {
            return Ok(Some(FlowRefused::ItemMissing));
        };
        Ok(proposable(&c, &parent)?)
    }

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
            let split = latest_split_in(&tx, &parent.project)?;
            mark_latest_in(&tx, split, &id, &key.at)?;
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

    /// When the first step of any item of `project` was taken; none: no step yet.
    pub fn first_step_at(&self, project: &str) -> Result<Option<String>> {
        let c = self.read()?;
        let at: Option<String> = c.query_row(
            "SELECT MIN(s.at) FROM steps s JOIN items i ON i.id = s.item WHERE i.project = ?1",
            params![project],
            |r| r.get(0),
        )?;
        Ok(at)
    }

    /// Every seat that filed a ticket on `project` (claimed, handed in, reviewed: an AI that
    /// worked on it), once each with its last ticket's time, the latest first, then by seat
    /// (39ac5 r40: the board's 「N 位 AI 做過」). The person's tickets are not a seat's.
    pub fn seats_ever(&self, project: &str) -> Result<Vec<(String, String)>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT who, MAX(at) AS last FROM tickets WHERE project = ?1 AND who != ?2
             GROUP BY who ORDER BY last DESC, who",
        )?;
        let rows = st.query_map(params![project, PERSON], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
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
        // before the writer's: the last to close writes -wal back, which a read-only one cannot
        self.idle.close();
        drop(self.tx.take());
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

// ---- FLOW 6.2: the four features (version V_FOUR) ----

/// A wait that holds a small item grown past the fast lane (6.2.1).
pub const WAIT_SMALL_GROWN: &str = "small_grown";
/// A wait that holds a step at the usage limit (6.2.3).
pub const WAIT_USAGE_LIMIT: &str = "usage_limit";
/// The one reminder at 80 % of a limit (6.2.3).
pub const WAIT_USAGE_80: &str = "usage_80";
/// A rollback that stopped and says why (6.2.2): a list, never its window.
pub const WAIT_ROLLBACK: &str = "rollback_stopped";
/// A council (2.5) that stopped for the person: too few answers, the summary failed, the
/// summarizer was the author when it opened, a conclusion to read, the usage limit before a send.
pub const WAIT_COUNCIL: &str = "council_waiting";
/// Every kind of wait aibd writes.
pub const WAIT_KINDS: [&str; 5] = [
    WAIT_SMALL_GROWN,
    WAIT_USAGE_LIMIT,
    WAIT_USAGE_80,
    WAIT_ROLLBACK,
    WAIT_COUNCIL,
];
/// The mark of a task made in the fast lane (小事).
pub const MARK_SMALL: &str = "small";
/// Answers to a grown small task: 照小事繼續 (not asked again for it) or 轉一般流程.
pub const SMALL_KEEP: &str = "keep";
pub const SMALL_GENERAL: &str = "general";
/// Answers to a step held at the limit: 這次繼續 (this step only), or the limit raised.
pub const USAGE_GO_ON: &str = "go_on";
pub const USAGE_RAISED: &str = "raised";
/// The answer to a wait that only tells (the 80 % reminder, a rollback that stopped).
pub const WAIT_SEEN: &str = "seen";
/// The most rollbacks one item has (refs `…/snapshot/<n>`, `…/rollback/<n>`).
pub const ROLLBACK_N_MAX: i64 = 9999;
/// How a rollback ended.
pub const ROLLBACK_DONE: &str = "done";
pub const ROLLBACK_STOPPED: &str = "stopped";
pub const ROLLBACK_INTERRUPTED: &str = "interrupted";

/// A question in 等你, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitRow {
    pub id: String,
    pub project: String,
    pub item: Option<String>,
    pub kind: String,
    pub key: String,
    pub content_json: String,
    pub content_sha256: String,
    pub step_json: Option<String>,
    pub made_at: String,
}

/// An answer to a wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitAnswerRow {
    pub id: String,
    pub wait: String,
    pub answer: String,
    pub content_sha256: String,
    pub by: String,
    pub at: String,
}

/// A wait with its answer, and whether it is the latest row of its key (only that one is open).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitView {
    pub wait: WaitRow,
    pub answer: Option<WaitAnswerRow>,
    pub latest: bool,
}

impl WaitView {
    /// Asked and not answered, and not asked again since.
    pub fn open(&self) -> bool {
        self.latest && self.answer.is_none()
    }
}

/// Usage aibd counted (6.2.3); `milli` none: not counted toward the limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageRow {
    pub id: String,
    pub project: String,
    pub item: Option<String>,
    pub brand: String,
    pub milli: Option<i64>,
    pub at: String,
}

/// What a usage row left: the project's total counted, its limit, and the 80 % reminder when
/// this row is the one that crossed it (once a limit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageAfter {
    pub total: i64,
    pub budget: Option<i64>,
    pub warned: Option<WaitRow>,
}

/// A rollback begun (its number is the store's, the next of its item).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRollback {
    pub id: String,
    pub project: String,
    pub item: String,
    pub undo_of: Option<String>,
    pub b: String,
    pub h: String,
    pub c: String,
    pub list_sha256: String,
    pub who: String,
    pub at: String,
    /// Which rollback of its item this one is, as the person was shown it: another number by the
    /// time it begins is `StepMoved`, nothing written (afb95 int6 N3). `None`: not compared.
    pub nth: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollbackRow {
    pub id: String,
    pub project: String,
    pub item: String,
    pub n: i64,
    pub undo_of: Option<String>,
    pub b: String,
    pub h: String,
    pub c: String,
    pub list_sha256: String,
    pub who: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollbackEndRow {
    pub id: String,
    pub rollback: String,
    pub result: String,
    pub snapshot: Option<String>,
    pub made: Option<String>,
    pub reason: Option<String>,
    pub at: String,
}

const WAIT_SELECT: &str = "SELECT id, project, item, kind, key, content_json, content_sha256, \
                           step_json, made_at FROM waits";

fn wait_from(r: &Row<'_>) -> rusqlite::Result<WaitRow> {
    Ok(WaitRow {
        id: r.get(0)?,
        project: r.get(1)?,
        item: r.get(2)?,
        kind: r.get(3)?,
        key: r.get(4)?,
        content_json: r.get(5)?,
        content_sha256: r.get(6)?,
        step_json: r.get(7)?,
        made_at: r.get(8)?,
    })
}

const WAIT_ANSWER_SELECT: &str =
    "SELECT id, wait, answer, content_sha256, by, at FROM wait_answers";

fn wait_answer_from(r: &Row<'_>) -> rusqlite::Result<WaitAnswerRow> {
    Ok(WaitAnswerRow {
        id: r.get(0)?,
        wait: r.get(1)?,
        answer: r.get(2)?,
        content_sha256: r.get(3)?,
        by: r.get(4)?,
        at: r.get(5)?,
    })
}

const ROLLBACK_SELECT: &str = "SELECT id, project, item, n, undo_of, b, h, c, list_sha256, who, \
                               at FROM rollbacks";

fn rollback_from(r: &Row<'_>) -> rusqlite::Result<RollbackRow> {
    Ok(RollbackRow {
        id: r.get(0)?,
        project: r.get(1)?,
        item: r.get(2)?,
        n: r.get(3)?,
        undo_of: r.get(4)?,
        b: r.get(5)?,
        h: r.get(6)?,
        c: r.get(7)?,
        list_sha256: r.get(8)?,
        who: r.get(9)?,
        at: r.get(10)?,
    })
}

const ROLLBACK_END_SELECT: &str =
    "SELECT id, rollback, result, snapshot, made, reason, at FROM rollback_ends";

fn rollback_end_from(r: &Row<'_>) -> rusqlite::Result<RollbackEndRow> {
    Ok(RollbackEndRow {
        id: r.get(0)?,
        rollback: r.get(1)?,
        result: r.get(2)?,
        snapshot: r.get(3)?,
        made: r.get(4)?,
        reason: r.get(5)?,
        at: r.get(6)?,
    })
}

/// The latest row of a wait's key in its project.
fn latest_wait_in(c: &Connection, project: &str, key: &str) -> rusqlite::Result<Option<WaitRow>> {
    c.query_row(
        &format!("{WAIT_SELECT} WHERE project = ?1 AND key = ?2 ORDER BY rowid DESC LIMIT 1"),
        params![project, key],
        wait_from,
    )
    .optional()
}

fn wait_in(c: &Connection, id: &str) -> rusqlite::Result<Option<WaitRow>> {
    c.query_row(
        &format!("{WAIT_SELECT} WHERE id = ?1"),
        params![id],
        wait_from,
    )
    .optional()
}

fn answered_in(c: &Connection, wait: &str) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS (SELECT 1 FROM wait_answers WHERE wait = ?1)",
        params![wait],
        |r| r.get(0),
    )
}

/// [`FlowDb::put_wait`] in a transaction: the latest open row of the key with the same words
/// (`false`: nothing written), else `w` inserted (`true`).
fn put_wait_in(tx: &Transaction<'_>, w: &WaitRow) -> rusqlite::Result<(WaitRow, bool)> {
    if let Some(l) = latest_wait_in(tx, &w.project, &w.key)? {
        if l.content_sha256 == w.content_sha256 && !answered_in(tx, &l.id)? {
            return Ok((l, false));
        }
    }
    insert_wait(tx, w)?;
    Ok((w.clone(), true))
}

fn insert_wait(tx: &Transaction<'_>, w: &WaitRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO waits (id, project, item, kind, key, content_json, content_sha256,
                            step_json, made_at, journaled)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0)",
        params![
            w.id,
            w.project,
            w.item,
            w.kind,
            w.key,
            w.content_json,
            w.content_sha256,
            w.step_json,
            w.made_at
        ],
    )
}

/// The answer written when the wait is the latest of its key, not answered, and its words are
/// the ones answered (6.2.4: 內容變了重問); else why not.
fn answer_wait_in(
    tx: &Transaction<'_>,
    a: &WaitAnswerRow,
) -> rusqlite::Result<std::result::Result<(), FlowRefused>> {
    let Some(w) = wait_in(tx, &a.wait)? else {
        return Ok(Err(FlowRefused::WaitMissing));
    };
    let latest = latest_wait_in(tx, &w.project, &w.key)?;
    if latest.map(|l| l.id) != Some(w.id.clone()) {
        return Ok(Err(FlowRefused::WaitChanged));
    }
    if answered_in(tx, &w.id)? {
        return Ok(Err(FlowRefused::WaitAnswered));
    }
    if w.content_sha256 != a.content_sha256 {
        return Ok(Err(FlowRefused::WaitChanged));
    }
    tx.execute(
        "INSERT INTO wait_answers (id, wait, answer, content_sha256, by, at, journaled)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
        params![a.id, a.wait, a.answer, a.content_sha256, a.by, a.at],
    )?;
    Ok(Ok(()))
}

/// The usage the project counted toward its limit: the rows of `usage_counts` with a
/// conversion, and what the turns of its AIs wrote and read for the first time
/// ([`rounds`], every item of the project; one put aside is spent all the same).
fn usage_total_in(c: &Connection, project: &str) -> rusqlite::Result<i64> {
    c.query_row(
        "SELECT (SELECT COALESCE(SUM(milli), 0) FROM usage_counts WHERE project = ?1)
              + (SELECT COALESCE(SUM(s.output + s.fresh), 0)
                   FROM round_shares s JOIN items i ON i.id = s.item WHERE i.project = ?1)",
        params![project],
        |r| r.get(0),
    )
}

/// What stands behind a project's usage: whether anything of it has a number at all (none: the
/// total is no 0, it is not known), and whether something worked here has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageKnown {
    pub any: bool,
    pub all: bool,
}

/// [`UsageKnown`] of `project`. Without a number: a row with no conversion, a turn whose program
/// said none, and a seat that wrote or reviewed here with no turn told (a codex seat).
fn usage_known_in(c: &Connection, project: &str) -> rusqlite::Result<UsageKnown> {
    c.query_row(
        "WITH shares AS (
             SELECT r.seat AS seat, s.output AS n
               FROM round_shares s JOIN items i ON i.id = s.item JOIN rounds r ON r.id = s.round
              WHERE i.project = ?1),
         worked AS (
             SELECT substr(s.who, 6) AS seat FROM spans s
               JOIN items i ON i.id = substr(s.run, length(?2) + 1)
              WHERE i.project = ?1 AND substr(s.run, 1, length(?2)) = ?2
                AND s.kind = 'work' AND substr(s.who, 1, 5) = 'seat:'
             UNION
             SELECT t.who FROM tickets t JOIN items i ON i.id = t.item
              WHERE i.project = ?1 AND t.kind = 'review' AND t.who <> ?3)
         SELECT EXISTS (SELECT 1 FROM usage_counts WHERE project = ?1 AND milli IS NOT NULL)
             OR EXISTS (SELECT 1 FROM shares WHERE n IS NOT NULL),
                EXISTS (SELECT 1 FROM usage_counts WHERE project = ?1 AND milli IS NULL)
             OR EXISTS (SELECT 1 FROM shares WHERE n IS NULL)
             OR EXISTS (SELECT 1 FROM worked WHERE seat NOT IN (SELECT seat FROM shares))",
        params![project, dry::FLOW_RUN_PREFIX, PERSON],
        |r| {
            Ok(UsageKnown {
                any: r.get(0)?,
                all: !r.get::<_, bool>(1)?,
            })
        },
    )
}

/// The 80 % reminder of `project` at its usage now, written when its limit is that near and it
/// has none for this limit yet (`usage_80:<limit>`; a limit changed is counted again).
fn remind_80_in(
    tx: &Transaction<'_>,
    p: &ProjectRow,
    total: i64,
    wait_id: String,
    at: &str,
) -> rusqlite::Result<Option<WaitRow>> {
    let Some(budget) = p.budget_milli.filter(|b| usage_past_80(total, *b)) else {
        return Ok(None);
    };
    let key = format!("{WAIT_USAGE_80}:{budget}");
    if latest_wait_in(tx, &p.id, &key)?.is_some() {
        return Ok(None);
    }
    let text = json!({ "budget_milli": budget, "used_milli": total }).to_string();
    let w = WaitRow {
        id: wait_id,
        project: p.id.clone(),
        item: None,
        kind: WAIT_USAGE_80.to_owned(),
        key,
        content_sha256: sha256_hex(&text),
        content_json: text,
        step_json: None,
        made_at: at.to_owned(),
    };
    insert_wait(tx, &w)?;
    Ok(Some(w))
}

/// 80 % of a limit reached: `total * 100 >= budget * 80`, a limit above 0 only.
pub fn usage_past_80(total: i64, budget: i64) -> bool {
    budget > 0 && total.saturating_mul(100) >= budget.saturating_mul(80)
}

/// The limit reached: a limit above 0 and the total at it or past it.
pub fn usage_at_limit(total: i64, budget: Option<i64>) -> bool {
    budget.is_some_and(|b| b > 0 && total >= b)
}

/// The rollback of `project` begun and not ended, if one is.
fn running_rollback_in(c: &Connection, project: &str) -> rusqlite::Result<Option<RollbackRow>> {
    c.query_row(
        &format!(
            "{ROLLBACK_SELECT} WHERE project = ?1
             AND id NOT IN (SELECT rollback FROM rollback_ends) ORDER BY rowid LIMIT 1"
        ),
        params![project],
        rollback_from,
    )
    .optional()
}

/// A rollback of the item's project runs (an item not there: none).
fn rolling_back_in(c: &Connection, item: &str) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS (SELECT 1 FROM rollbacks r JOIN items i ON i.project = r.project
                        WHERE i.id = ?1
                          AND r.id NOT IN (SELECT rollback FROM rollback_ends))",
        params![item],
        |r| r.get(0),
    )
}

/// `step` is written in the answer's own transaction (aeb5c 6.2 M3): `Some(false)`, it could not
/// be (the caller drops the transaction): the task moved, a rollback holds it, or it is put
/// aside (aeb5c int6 L2: answered then, its step would never be made once it is taken back).
fn answer_moves_in(tx: &Transaction<'_>, step: Option<&StepWrite>) -> Result<Option<bool>> {
    let Some(w) = step else {
        return Ok(None);
    };
    if aside_in(tx, &w.step.item)? {
        return Ok(Some(false));
    }
    move_in(tx, w).map(Some)
}

/// An answer of 等你 as written, and whether the step its wait held moved with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    pub row: WaitAnswerRow,
    pub moved: bool,
}

impl FlowDb {
    // ---- FLOW 6.2.4: 等你, one list (做法 r2 §4) ----

    /// A question put in 等你: the latest row of its key when that one is open and says the same
    /// words (`false`: nothing written), else this row (`true`). A question answered and asked
    /// again is a new row.
    pub fn put_wait(&self, w: WaitRow) -> Result<(WaitRow, bool)> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let put = put_wait_in(&tx, &w)?;
            if put.1 {
                tx.commit()?;
            }
            Ok(put)
        })
    }

    /// Every wait of the project with its answer, in the order asked.
    pub fn waits_of(&self, project: &str) -> Result<Vec<WaitView>> {
        let c = self.read()?;
        let waits: Vec<WaitRow> = {
            let mut st = c.prepare(&format!("{WAIT_SELECT} WHERE project = ?1 ORDER BY rowid"))?;
            let rows = st.query_map(params![project], wait_from)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut out = Vec::new();
        for (i, w) in waits.iter().enumerate() {
            let answer = c
                .query_row(
                    &format!("{WAIT_ANSWER_SELECT} WHERE wait = ?1"),
                    params![w.id],
                    wait_answer_from,
                )
                .optional()?;
            // rowid order: a later row of the same key is the question asked again
            let latest = !waits[i + 1..].iter().any(|o| o.key == w.key);
            out.push(WaitView {
                wait: w.clone(),
                answer,
                latest,
            });
        }
        Ok(out)
    }

    /// One wait by its id.
    pub fn wait_by_id(&self, id: &str) -> Result<Option<WaitRow>> {
        let c = self.read()?;
        Ok(wait_in(&c, id)?)
    }

    /// One answer by its id (its event).
    pub fn wait_answer_by_id(&self, id: &str) -> Result<Option<WaitAnswerRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{WAIT_ANSWER_SELECT} WHERE id = ?1"),
            params![id],
            wait_answer_from,
        )
        .optional()?)
    }

    /// The person's answer with the request, in one transaction: only the latest row of its key,
    /// not answered yet, with the words answered (`WaitChanged`, `WaitAnswered`, `WaitMissing`
    /// else). An answer is a list's, never a window's (afb95 N1). `step`, the step the wait held,
    /// is written with it: both or neither (`StepMoved`, nothing kept: asked again it is read
    /// again).
    pub fn answer_wait(
        &self,
        a: WaitAnswerRow,
        step: Option<StepWrite>,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&WaitAnswerRow) -> String + Send + 'static,
    ) -> Result<Wrote<Answered>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if let Err(why) = answer_wait_in(&tx, &a)? {
                return refused(tx, &key, keep, why);
            }
            let moved = match answer_moves_in(&tx, step.as_ref())? {
                Some(false) => return Ok(Wrote::Refused(FlowRefused::StepMoved)),
                Some(true) => true,
                None => false,
            };
            keep_in(&tx, &key, &answer(&a))?;
            tx.commit()?;
            Ok(Wrote::New(Answered { row: a, moved }))
        })
    }

    /// aibd's own answer (no request: a limit raised answers the waits it frees), with the step
    /// the wait held, both or neither: the wait is open still when the step could not be.
    pub fn answer_wait_aibd(
        &self,
        a: WaitAnswerRow,
        step: Option<StepWrite>,
    ) -> Result<Option<Answered>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if answer_wait_in(&tx, &a)?.is_err() {
                return Ok(None);
            }
            let moved = match answer_moves_in(&tx, step.as_ref())? {
                Some(false) => return Ok(None),
                Some(true) => true,
                None => false,
            };
            tx.commit()?;
            Ok(Some(Answered { row: a, moved }))
        })
    }

    /// 照小事繼續 was answered for this task once (6.2.1: not asked again).
    pub fn small_kept(&self, item: &str) -> Result<bool> {
        let c = self.read()?;
        Ok(c.query_row(
            "SELECT EXISTS (SELECT 1 FROM wait_answers a JOIN waits w ON w.id = a.wait
                            WHERE w.item = ?1 AND w.kind = ?2 AND a.answer = ?3)",
            params![item, WAIT_SMALL_GROWN, SMALL_KEEP],
            |r| r.get(0),
        )?)
    }

    /// The task was made in the fast lane (its `small` mark).
    pub fn is_small(&self, item: &str) -> Result<bool> {
        let c = self.read()?;
        Ok(c.query_row(
            "SELECT EXISTS (SELECT 1 FROM item_marks WHERE item = ?1 AND kind = ?2)",
            params![item, MARK_SMALL],
            |r| r.get(0),
        )?)
    }

    // ---- FLOW 6.2.1: 小事 (做法 r2 §1) ----

    /// A task in the fast lane: the item as [`FlowDb::add_item`] adds it, its `small` mark and
    /// its rulebook 快速通道 (`assign`, a `rulebook_assigns` row with its event), all in one
    /// transaction with the request.
    pub fn add_small_item(
        &self,
        it: NewItem,
        assign: AssignRow,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ItemRow) -> String + Send + 'static,
    ) -> Result<Wrote<ItemRow>> {
        self.add_item_as(it, Some(assign), None, key, keep, answer)
    }

    // ---- FLOW 6.2.3: usage and its limit (做法 r2 §3) ----

    /// A usage row, and in the same transaction the 80 % reminder when this row crossed it: once
    /// a limit (`usage_80:<limit>`; a limit changed is counted again).
    pub fn add_usage(&self, u: UsageRow, wait_id: String) -> Result<UsageAfter> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let Some(p) = project_in(&tx, &u.project)? else {
                return Err(StoreError::Invalid("usage of no project"));
            };
            tx.execute(
                "INSERT INTO usage_counts (id, project, item, brand, milli, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![u.id, u.project, u.item, u.brand, u.milli, u.at],
            )?;
            let total = usage_total_in(&tx, &u.project)?;
            let warned = remind_80_in(&tx, &p, total, wait_id, &u.at)?;
            tx.commit()?;
            Ok(UsageAfter {
                total,
                budget: p.budget_milli,
                warned,
            })
        })
    }

    /// The 80 % reminder after a turn was counted ([`FlowDb::round_ended`]): the one written now,
    /// or none (no limit, not that near, or said already for this limit).
    pub fn remind_80(&self, project: &str, wait_id: String, at: &str) -> Result<Option<WaitRow>> {
        let (project, at) = (project.to_owned(), at.to_owned());
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let Some(p) = project_in(&tx, &project)? else {
                return Ok(None);
            };
            let total = usage_total_in(&tx, &project)?;
            let w = remind_80_in(&tx, &p, total, wait_id, &at)?;
            tx.commit()?;
            Ok(w)
        })
    }

    /// Whether the project's usage has a number at all, and whether everything in it has one.
    pub fn usage_known(&self, project: &str) -> Result<UsageKnown> {
        let c = self.read()?;
        Ok(usage_known_in(&c, project)?)
    }

    /// The usage the project counted toward its limit.
    pub fn usage_total(&self, project: &str) -> Result<i64> {
        let c = self.read()?;
        Ok(usage_total_in(&c, project)?)
    }

    /// Every usage row of the project, in the order counted.
    pub fn usage_of(&self, project: &str) -> Result<Vec<UsageRow>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT id, project, item, brand, milli, at FROM usage_counts
             WHERE project = ?1 ORDER BY rowid",
        )?;
        let rows = st.query_map(params![project], |r| {
            Ok(UsageRow {
                id: r.get(0)?,
                project: r.get(1)?,
                item: r.get(2)?,
                brand: r.get(3)?,
                milli: r.get(4)?,
                at: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The project's limit set (none: no limit) if it is still at `rev` (`Stale` with the rev now
    /// else), with the request; the project's rev moves on.
    pub fn set_budget(
        &self,
        project: String,
        rev: i64,
        budget: Option<i64>,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ProjectRow) -> String + Send + 'static,
    ) -> Result<Wrote<ProjectRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(now) = project_in(&tx, &project)? else {
                return refused(tx, &key, keep, FlowRefused::ProjectMissing);
            };
            if now.rev != rev {
                return refused(tx, &key, keep, FlowRefused::Stale(now.rev));
            }
            tx.execute(
                "UPDATE projects SET budget_milli = ?1, rev = rev + 1 WHERE id = ?2",
                params![budget, project],
            )?;
            let row = project_in(&tx, &project)?.ok_or(StoreError::Invalid("project gone"))?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    // ---- FLOW 6.2.2: 一鍵退回 (做法 r2 §2) ----

    /// A rollback begun, the project locked from now: `RollbackRunning` while one of the project
    /// has no end, `RollbackFull` past [`ROLLBACK_N_MAX`] of the item; its number is the next of
    /// its item, read in this transaction.
    pub fn begin_rollback(
        &self,
        r: NewRollback,
    ) -> Result<std::result::Result<RollbackRow, FlowRefused>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if running_rollback_in(&tx, &r.project)?.is_some() {
                return Ok(Err(FlowRefused::RollbackRunning));
            }
            let last: Option<i64> = tx.query_row(
                "SELECT MAX(n) FROM rollbacks WHERE item = ?1",
                params![r.item],
                |q| q.get(0),
            )?;
            let n = last.unwrap_or(0) + 1;
            if n > ROLLBACK_N_MAX {
                return Ok(Err(FlowRefused::RollbackFull));
            }
            if r.nth.is_some_and(|shown| shown != n) {
                return Ok(Err(FlowRefused::StepMoved));
            }
            let row = RollbackRow {
                id: r.id,
                project: r.project,
                item: r.item,
                n,
                undo_of: r.undo_of,
                b: r.b,
                h: r.h,
                c: r.c,
                list_sha256: r.list_sha256,
                who: r.who,
                at: r.at,
            };
            tx.execute(
                "INSERT INTO rollbacks (id, project, item, n, undo_of, b, h, c, list_sha256, who,
                                        at, journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0)",
                params![
                    row.id,
                    row.project,
                    row.item,
                    row.n,
                    row.undo_of,
                    row.b,
                    row.h,
                    row.c,
                    row.list_sha256,
                    row.who,
                    row.at
                ],
            )?;
            tx.commit()?;
            Ok(Ok(row))
        })
    }

    /// A rollback's end, once (`false`: it has one; the lock is gone either way).
    pub fn end_rollback(&self, e: RollbackEndRow) -> Result<bool> {
        Ok(self.end_rollback_asking(e, None)?.0)
    }

    /// [`Self::end_rollback`] with the question it leaves for the person, in one transaction
    /// (aeb5c 6.2 L2): a stop is never ended with its 等你 missing. The wait as
    /// [`Self::put_wait`] gives it; none when the rollback had its end.
    pub fn end_rollback_asking(
        &self,
        e: RollbackEndRow,
        wait: Option<WaitRow>,
    ) -> Result<(bool, Option<(WaitRow, bool)>)> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let had: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM rollback_ends WHERE rollback = ?1)",
                params![e.rollback],
                |r| r.get(0),
            )?;
            if had {
                return Ok((false, None));
            }
            tx.execute(
                "INSERT INTO rollback_ends (id, rollback, result, snapshot, made, reason, at,
                                            journaled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
                params![e.id, e.rollback, e.result, e.snapshot, e.made, e.reason, e.at],
            )?;
            let put = wait.map(|w| put_wait_in(&tx, &w)).transpose()?;
            tx.commit()?;
            Ok((true, put))
        })
    }

    /// The project's rollback running now, if one is (6.2.2 §2.1: every way in asks this).
    pub fn rollback_running(&self, project: &str) -> Result<Option<RollbackRow>> {
        let c = self.read()?;
        Ok(running_rollback_in(&c, project)?)
    }

    /// Every rollback begun and not ended, of every project (aibd's start ends them).
    pub fn rollbacks_unended(&self) -> Result<Vec<RollbackRow>> {
        let c = self.read()?;
        Ok(all_of(
            &c,
            &format!(
                "{ROLLBACK_SELECT} WHERE id NOT IN (SELECT rollback FROM rollback_ends)
                 ORDER BY rowid"
            ),
            rollback_from,
        )?)
    }

    /// Every rollback of the project with its end, in the order begun.
    pub fn rollbacks_of(
        &self,
        project: &str,
    ) -> Result<Vec<(RollbackRow, Option<RollbackEndRow>)>> {
        let c = self.read()?;
        let rows: Vec<RollbackRow> = {
            let mut st = c.prepare(&format!(
                "{ROLLBACK_SELECT} WHERE project = ?1 ORDER BY rowid"
            ))?;
            let rows = st.query_map(params![project], rollback_from)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut out = Vec::new();
        for r in rows {
            let end = c
                .query_row(
                    &format!("{ROLLBACK_END_SELECT} WHERE rollback = ?1"),
                    params![r.id],
                    rollback_end_from,
                )
                .optional()?;
            out.push((r, end));
        }
        Ok(out)
    }

    /// One rollback by its id.
    pub fn rollback_by_id(&self, id: &str) -> Result<Option<RollbackRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{ROLLBACK_SELECT} WHERE id = ?1"),
            params![id],
            rollback_from,
        )
        .optional()?)
    }

    /// One end by its id (its event).
    pub fn rollback_end_by_id(&self, id: &str) -> Result<Option<RollbackEndRow>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("{ROLLBACK_END_SELECT} WHERE id = ?1"),
            params![id],
            rollback_end_from,
        )
        .optional()?)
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

    /// `t` keeps its rows: a delete of one is refused; with no row (none fires the trigger) the
    /// trigger is there.
    fn keeps_rows(c: &Connection, t: &str) -> bool {
        let n: i64 = c
            .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
            .expect("count");
        if n > 0 {
            return refused(c.execute(&format!("DELETE FROM {t}"), []));
        }
        let on: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name = ?1
                 AND tbl_name = ?2",
                [&format!("{t}_no_delete"), t],
                |r| r.get(0),
            )
            .expect("triggers");
        on == 1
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
        // FLOW 2.4 (afb95 r4 N1): a refusal's row changes only by counting up
        assert_eq!(table_cols(&c, "tool_refusals"), CU_REFUSAL_COLS);
        let sql = trigger_sql(&c, "tool_refusals_no_update");
        for col in CU_REFUSAL_FIXED {
            assert!(
                sql.contains(&format!("NEW.{col} IS OLD.{col}")),
                "tool_refusals {col}"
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
            | FlowRefused::TicketChanged(_)
            | FlowRefused::TreeStale(_)
            | FlowRefused::Cycle
            | FlowRefused::AlreadySkipped
            | FlowRefused::LineMissing(_)
            | FlowRefused::StepMoved
            | FlowRefused::RulebookMissing
            | FlowRefused::RulebookStale(_)
            | FlowRefused::NothingToUndo
            | FlowRefused::ItemDone
            | FlowRefused::NotSmallItem
            | FlowRefused::EmptySmallItem
            | FlowRefused::ProposalMissing
            | FlowRefused::AlreadyAccepted
            | FlowRefused::NotEstimated
            | FlowRefused::DoneSentBack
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
            | FlowRefused::BreakerChanged
            | FlowRefused::DraftChanged
            | FlowRefused::SummaryRunning
            | FlowRefused::SummaryMissing
            | FlowRefused::RollbackRunning
            | FlowRefused::RollbackFull
            | FlowRefused::WaitMissing
            | FlowRefused::WaitChanged
            | FlowRefused::WaitAnswered => None,
            FlowRefused::Answer { body, keep, .. } => keep.then(|| body.clone()),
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
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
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
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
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

    /// What a file below version 6 does not have, versions 7's, 8's and 9's ([`V_LOOKBACKS`])
    /// tables with it (as `DROP_V4`).
    const DROP_V6: &str = "
        DROP TRIGGER ticket_checks_no_update; DROP TRIGGER ticket_checks_no_delete;
        DROP TRIGGER ticket_checks_no_reuse; DROP TABLE ticket_checks;
        DROP TRIGGER rulebooks_no_update; DROP TRIGGER rulebooks_no_delete;
        DROP TRIGGER rulebooks_no_reuse; DROP TABLE rulebooks;
        DROP TRIGGER rulebook_versions_no_update; DROP TRIGGER rulebook_versions_no_delete;
        DROP TRIGGER rulebook_versions_no_reuse; DROP TABLE rulebook_versions;
        DROP TRIGGER dev_flow_settings_no_update; DROP TRIGGER dev_flow_settings_no_delete;
        DROP TRIGGER dev_flow_settings_no_reuse; DROP TABLE dev_flow_settings;
        DROP TRIGGER rulebook_assigns_no_update; DROP TRIGGER rulebook_assigns_no_delete;
        DROP TRIGGER rulebook_assigns_no_reuse; DROP TABLE rulebook_assigns;
        DROP TRIGGER task_rules_no_update; DROP TRIGGER task_rules_no_delete;
        DROP TRIGGER task_rules_no_reuse; DROP TABLE task_rules;
        DROP TRIGGER backfills_no_update; DROP TRIGGER backfills_no_delete;
        DROP TRIGGER backfills_no_reuse; DROP TABLE backfills;
        DROP TRIGGER backfill_steps_no_update; DROP TRIGGER backfill_steps_no_delete;
        DROP TRIGGER backfill_steps_no_reuse; DROP TABLE backfill_steps;
        DROP TRIGGER rulebook_names_no_update; DROP TRIGGER rulebook_names_no_delete;
        DROP TRIGGER rulebook_names_no_reuse; DROP TABLE rulebook_names;
        DROP TRIGGER rulebook_marks_no_update; DROP TRIGGER rulebook_marks_no_delete;
        DROP TRIGGER rulebook_marks_no_reuse; DROP TABLE rulebook_marks;
        DROP TRIGGER step_langs_no_update; DROP TRIGGER step_langs_no_delete;
        DROP TRIGGER step_langs_no_reuse; DROP TABLE step_langs;
        DROP TRIGGER review_calls_no_update; DROP TRIGGER review_calls_no_delete;
        DROP TRIGGER review_calls_no_reuse; DROP TABLE review_calls;
        DROP TRIGGER lookbacks_no_update; DROP TRIGGER lookbacks_no_delete;
        DROP TRIGGER lookbacks_no_reuse; DROP TABLE lookbacks;";

    /// What a file below version 7 does not have, version 8's and 9's ([`V_LOOKBACKS`]) tables
    /// with it (version 7's own test takes it away).
    const DROP_V7: &str = "
        DROP TRIGGER rulebooks_no_update; DROP TRIGGER rulebooks_no_delete;
        DROP TRIGGER rulebooks_no_reuse; DROP TABLE rulebooks;
        DROP TRIGGER rulebook_versions_no_update; DROP TRIGGER rulebook_versions_no_delete;
        DROP TRIGGER rulebook_versions_no_reuse; DROP TABLE rulebook_versions;
        DROP TRIGGER dev_flow_settings_no_update; DROP TRIGGER dev_flow_settings_no_delete;
        DROP TRIGGER dev_flow_settings_no_reuse; DROP TABLE dev_flow_settings;
        DROP TRIGGER rulebook_assigns_no_update; DROP TRIGGER rulebook_assigns_no_delete;
        DROP TRIGGER rulebook_assigns_no_reuse; DROP TABLE rulebook_assigns;
        DROP TRIGGER task_rules_no_update; DROP TRIGGER task_rules_no_delete;
        DROP TRIGGER task_rules_no_reuse; DROP TABLE task_rules;
        DROP TRIGGER backfills_no_update; DROP TRIGGER backfills_no_delete;
        DROP TRIGGER backfills_no_reuse; DROP TABLE backfills;
        DROP TRIGGER backfill_steps_no_update; DROP TRIGGER backfill_steps_no_delete;
        DROP TRIGGER backfill_steps_no_reuse; DROP TABLE backfill_steps;
        DROP TRIGGER rulebook_names_no_update; DROP TRIGGER rulebook_names_no_delete;
        DROP TRIGGER rulebook_names_no_reuse; DROP TABLE rulebook_names;
        DROP TRIGGER rulebook_marks_no_update; DROP TRIGGER rulebook_marks_no_delete;
        DROP TRIGGER rulebook_marks_no_reuse; DROP TABLE rulebook_marks;
        DROP TRIGGER step_langs_no_update; DROP TRIGGER step_langs_no_delete;
        DROP TRIGGER step_langs_no_reuse; DROP TABLE step_langs;
        DROP TRIGGER review_calls_no_update; DROP TRIGGER review_calls_no_delete;
        DROP TRIGGER review_calls_no_reuse; DROP TABLE review_calls;
        DROP TRIGGER lookbacks_no_update; DROP TRIGGER lookbacks_no_delete;
        DROP TRIGGER lookbacks_no_reuse; DROP TABLE lookbacks;";

    /// [`V_LOOKBACKS`]'s table alone (FLOW 3.2.3).
    const DROP_LOOKBACKS: &str = "
        DROP TRIGGER lookbacks_no_update; DROP TRIGGER lookbacks_no_delete;
        DROP TRIGGER lookbacks_no_reuse; DROP TABLE lookbacks;";

    /// What a file below [`V_DRAFTS`] does not have (FLOW 4.1); every older-file test takes it
    /// away with the older versions' tables.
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
        DROP TRIGGER point_puts_no_reuse; DROP TABLE point_puts;";

    /// What a file below [`V_RESOURCE_MORE`] does not have (FLOW 乙段 3.4 其餘); every older-file
    /// test takes it away with the older versions' tables.
    const DROP_RESOURCE_MORE: &str = "
        DROP TRIGGER queue_events_no_update; DROP TRIGGER queue_events_no_delete;
        DROP TRIGGER queue_events_no_reuse; DROP TABLE queue_events;
        DROP TRIGGER queue_bypass_no_update; DROP TRIGGER queue_bypass_no_delete;
        DROP TRIGGER queue_bypass_no_reuse; DROP TABLE queue_bypass;
        DROP TRIGGER coordinators_no_update; DROP TRIGGER coordinators_no_delete;
        DROP TRIGGER coordinators_no_reuse; DROP TABLE coordinators;
        DROP TRIGGER cleanup_lists_no_update; DROP TRIGGER cleanup_lists_no_delete;
        DROP TRIGGER cleanup_lists_no_reuse; DROP TABLE cleanup_lists;
        DROP TRIGGER cleanups_no_update; DROP TRIGGER cleanups_no_delete;
        DROP TRIGGER cleanups_no_reuse; DROP TABLE cleanups;";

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
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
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
        // 18992 31t r1 N3: 對 on the done sent back is refused and nothing is written
        let t = NewTicket {
            id: "v9".into(),
            item: "i1".into(),
            kind: TicketKind::Verdict,
            body: "ok".into(),
            at: "t".into(),
        };
        let passed = db.verdict(t, "t1".into(), key("v9", "v9"), keep, |r| r.id.clone());
        assert_eq!(
            passed.expect("verdict"),
            Wrote::Refused(FlowRefused::DoneSentBack),
            "reason: ok_after_not_ok"
        );
        assert!(db.ticket("v9").expect("read").is_none());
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
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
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

    // 2.4.5 T8 (18992 M1) a done filed between a review's checks and its write: the write's own
    // transaction sees it, and neither the review nor its check is written
    #[test]
    fn a_review_whose_done_changed_in_between_is_not_written() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        assert!(matches!(
            role(&db, "ro1", Role::Review, "seat_b", true),
            Wrote::New(_)
        ));
        done_on_i1(&db, "d1");
        done_on_i1(&db, "d2");
        let review = |id: &str, of: ReviewOf, about: &str| {
            let t = NewTicket {
                id: id.into(),
                item: "i1".into(),
                kind: TicketKind::Review,
                body: "{}".into(),
                at: "t".into(),
            };
            let extra = TicketExtra {
                still: None,
                need: None,
                check: Some(checked(&"a".repeat(40))),
                step: None,
                review: of,
                about: Some(about.into()),
                wait: None,
                folder: None,
            };
            let who = Filer::Seat("seat_b".into());
            db.file_ticket_with(t, who, extra, key(id, id), keep, |r| r.id.clone())
                .expect("file")
        };
        assert_eq!(
            review("r1", ReviewOf::Done, "d1"),
            Wrote::Refused(FlowRefused::TicketChanged("d2".into()))
        );
        assert!(db.ticket("r1").expect("read").is_none(), "reason: kept");
        assert!(db.check("r1").expect("read").is_none(), "reason: kept");
        assert!(matches!(review("r2", ReviewOf::Done, "d2"), Wrote::New(_)));
        // 審做法 asks of the claim, never of the done (afb95 N2)
        let claim = NewTicket {
            id: "c9".into(),
            item: "i1".into(),
            kind: TicketKind::Claim,
            body: "{}".into(),
            at: "t".into(),
        };
        db.file_ticket(claim, Filer::Person, key("c9", "c9"), keep, |r| {
            r.id.clone()
        })
        .expect("claim");
        assert_eq!(
            review("r3", ReviewOf::Plan, "d2"),
            Wrote::Refused(FlowRefused::TicketChanged("c9".into())),
            "reason: plan_asked_of_the_done"
        );
        assert!(matches!(review("r4", ReviewOf::Plan, "c9"), Wrote::New(_)));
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
            still: None,
            need: None,
            check: Some(checked(&head)),
            step: Some(StepWrite {
                after: None,
                step: step_row("s1", "claim", "code", Some("c1")),
                close: Vec::new(),
                open: vec![work_span("sp1")],
                lang: None,
                own: None,
                backfill: None,
                gate: None,
                tested: None,
                over: Vec::new(),
            }),
            review: ReviewOf::Done,
            about: None,
            wait: None,
            folder: None,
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
            still: None,
            need: None,
            check: Some(checked(&head)),
            step: Some(StepWrite {
                after: None,
                step: step_row("s2", "claim", "code", Some("c2")),
                close: Vec::new(),
                open: vec![work_span("sp2")],
                lang: None,
                own: None,
                backfill: None,
                gate: None,
                tested: None,
                over: Vec::new(),
            }),
            review: ReviewOf::Done,
            about: None,
            wait: None,
            folder: None,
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
            lang: None,
            own: None,
            backfill: None,
            gate: None,
            tested: None,
            over: Vec::new(),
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
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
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

    // ---- FLOW 2.1 (version 7): rulebooks and ai_lang ----

    fn edit_to(db: &FlowDb, k: &str, base: i64, cells: CellsFrom) -> Wrote<RulebookVersion> {
        let v = NewVersion {
            rulebook: RULEBOOK_GENERAL.into(),
            base_version: base,
            cells,
            by: "page:1".into(),
        };
        db.add_version(v, key(k, k), keep, |r| r.id.clone())
            .expect("add_version")
    }

    fn new_version(w: Wrote<RulebookVersion>) -> RulebookVersion {
        match w {
            Wrote::New(v) => v,
            other => panic!("reason: no_new_version {other:?}"),
        }
    }

    // 40 (2.1 §2, 18992 N1 / L2) a new file has 一般開發 and its version 1 written from the
    // constant, its SHA-256 that of the text kept; the rows are only added; a version 6 file
    // gets the tables and version 1 when it opens
    #[test]
    fn version_1_of_general_is_the_constant_and_a_version_6_file_gets_it() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        let book = db
            .rulebook(RULEBOOK_GENERAL)
            .expect("read")
            .expect("general");
        assert!(book.builtin, "reason: general_not_builtin");
        assert_eq!(book.name, GENERAL_NAME_KEY);
        let first = db
            .rulebook_version(RULEBOOK_GENERAL, None)
            .expect("read")
            .expect("reason: no_version_1");
        assert_eq!(first.version, 1);
        assert_eq!(
            first.cells_json,
            builtin_json(BUILTIN_GENERAL),
            "reason: version_1_not_the_constant"
        );
        assert_eq!(
            first.sha256,
            sha256_hex(&first.cells_json),
            "reason: sha_not_of_the_text"
        );
        assert_eq!(
            cells_of_json(&first.cells_json),
            Some(builtin_cells(BUILTIN_GENERAL)),
            "reason: cells_do_not_read_back"
        );
        assert_eq!(first.note, NOTE_BUILTIN);
        assert!(
            db.unjournaled().expect("unjournaled").is_empty(),
            "reason: builtin_version_has_an_event"
        );
        drop(db);
        let c = raw(&p);
        assert!(refused(
            c.execute("UPDATE rulebook_versions SET cells_json = '[]'", [])
        ));
        assert!(refused(c.execute("DELETE FROM rulebook_versions", [])));
        assert!(refused(c.execute("UPDATE rulebooks SET name = 'x'", [])));
        // a row to delete: a trigger is a row's, so a DELETE on the new file's empty table
        // was never refused (the test, since 2.1, asked the trigger nothing)
        c.execute(
            "INSERT INTO dev_flow_settings (id, project, ai_lang, by, at)
             VALUES ('st1', 'p1', 'en', 'page:1', '2026-12-11T09:00:00.000Z')",
            [],
        )
        .expect("a setting");
        assert!(refused(c.execute("DELETE FROM dev_flow_settings", [])));
        c.execute_batch(DROP_V7).expect("drop 7");
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", 6).expect("back to 6");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "rulebook_versions"), VERSION_COLS);
        assert_eq!(table_cols(&c, "dev_flow_settings"), SETTING_COLS);
        let again = db
            .rulebook_version(RULEBOOK_GENERAL, Some(1))
            .expect("read");
        assert_eq!(
            again.map(|r| r.cells_json),
            Some(builtin_json(BUILTIN_GENERAL)),
            "reason: upgrade_wrote_no_version_1"
        );
    }

    // 41 (2.1 §2, 18992 L1) two changes on the same base: one new version, the second stale
    // with the latest; the same key again is the first answer; 還原預設 is version 1's text,
    // 取消還原 the text before it, and only after a 還原預設
    #[test]
    fn two_changes_on_the_same_base_write_one_version() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        let mut cells = builtin_cells(BUILTIN_GENERAL);
        cells[3].todo = vec![Line::Text("write it twice".into())];
        let text = cells_json(&cells);
        let second = new_version(edit_to(&db, "e1", 1, CellsFrom::Given(text.clone())));
        assert_eq!(second.version, 2);
        assert_eq!(second.sha256, sha256_hex(&text));
        let other = edit_to(&db, "e2", 1, CellsFrom::Given("[]".into()));
        assert_eq!(
            other,
            Wrote::Refused(FlowRefused::RulebookStale(2)),
            "reason: second_on_the_same_base_written"
        );
        let again = edit_to(&db, "e1", 1, CellsFrom::Given(text.clone()));
        assert!(
            matches!(again, Wrote::Replayed(_)),
            "reason: same_key_wrote_again"
        );
        // 一般開發's own rows: since version 8 the file also has 快速通道 and 嚴格's version 1
        let count: i64 = raw(&p)
            .query_row(
                "SELECT COUNT(*) FROM rulebook_versions WHERE rulebook = ?1",
                [RULEBOOK_GENERAL],
                |r| r.get(0),
            )
            .expect("count");
        assert_eq!(count, 2, "reason: more_than_one_new_version");
        let undo_first = edit_to(&db, "u0", 2, CellsFrom::UndoDefault);
        assert_eq!(undo_first, Wrote::Refused(FlowRefused::NothingToUndo));
        let back = new_version(edit_to(&db, "r1", 2, CellsFrom::Default));
        assert_eq!(back.cells_json, builtin_json(BUILTIN_GENERAL));
        assert_eq!(back.note, NOTE_RESTORE);
        let undone = new_version(edit_to(&db, "u1", 3, CellsFrom::UndoDefault));
        assert_eq!(undone.version, 4);
        assert_eq!(undone.cells_json, text, "reason: undo_not_the_text_before");
        let un = db.unjournaled().expect("unjournaled");
        assert_eq!(un.len(), 3, "reason: versions_not_journaled_later");
        assert_eq!(
            un[0].event_id(),
            "dev-flow:rulebook_versions:builtin:general@2"
        );
        let gone = NewVersion {
            rulebook: "nobody".into(),
            base_version: 1,
            cells: CellsFrom::Default,
            by: "page:1".into(),
        };
        let w = db.add_version(gone, key("g", "g"), keep, |r| r.id.clone());
        assert_eq!(
            w.expect("add"),
            Wrote::Refused(FlowRefused::RulebookMissing)
        );
    }

    // 42 (2.1 §2, aeb5c r2 L2) a project's ai_lang is its latest row; another project's is its
    // own; no project, nothing written
    #[test]
    fn a_projects_ai_lang_is_its_latest_row() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        assert_eq!(db.ai_lang("p1").expect("read"), None);
        let set = |id: &str, project: &str, lang: &str| {
            let s = SettingRow {
                id: id.into(),
                project: project.into(),
                ai_lang: lang.into(),
                by: "page:1".into(),
                at: "t".into(),
            };
            db.set_ai_lang(s, key(id, id), keep, |r| r.id.clone())
                .expect("set")
        };
        assert!(matches!(set("s1", "p1", "en"), Wrote::New(_)));
        assert!(matches!(set("s2", "p1", "ja"), Wrote::New(_)));
        let now = db.ai_lang("p1").expect("read").map(|s| s.ai_lang);
        assert_eq!(now.as_deref(), Some("ja"), "reason: not_the_latest");
        assert_eq!(
            set("s3", "none", "en"),
            Wrote::Refused(FlowRefused::ProjectMissing)
        );
        assert!(db.setting("s3").expect("read").is_none());
        assert_eq!(
            db.setting("s1")
                .expect("read")
                .map(|s| s.ai_lang)
                .as_deref(),
            Some("en")
        );
    }

    // ---- FLOW 2.2 (version 8) ----

    // 43 (2.2 §4, 18992 N1) 快速通道 and 嚴格 are built in, their version 1 the constants as
    // kept, with no event; a version 6 file gets them with version 8's tables
    #[test]
    fn fast_and_strict_are_the_constants_and_a_version_6_file_gets_them() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        let check = |db: &FlowDb| {
            for (id, name, table) in [
                (RULEBOOK_FAST, FAST_NAME_KEY, BUILTIN_FAST),
                (RULEBOOK_STRICT, STRICT_NAME_KEY, BUILTIN_STRICT),
            ] {
                let book = db.rulebook(id).expect("read");
                let book = book.expect("reason: not_built_in");
                assert!(book.builtin);
                assert_eq!(book.name, name);
                let first = db.rulebook_version(id, Some(1)).expect("read").expect("v1");
                assert_eq!(
                    first.cells_json,
                    builtin_json(table),
                    "reason: not_the_constant"
                );
                assert_eq!(first.sha256, sha256_hex(&first.cells_json));
            }
        };
        check(&db);
        let strict: Vec<&str> = BUILTIN_STRICT.iter().map(|c| c.kind).collect();
        assert_eq!(
            strict,
            [
                "claim",
                "plan",
                "review_plan",
                "code",
                "hand_in",
                "review_self",
                "review_other",
                "review_person",
                "lookback"
            ]
        );
        let fast: Vec<&str> = BUILTIN_FAST.iter().map(|c| c.kind).collect();
        assert_eq!(
            fast,
            [
                "claim",
                "plan",
                "code",
                "hand_in",
                "review_other",
                "lookback"
            ]
        );
        assert!(db.unjournaled().expect("unjournaled").is_empty());
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_V7).expect("drop 7 and 8");
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", 6).expect("back to 6");
        drop(c);
        let db = open_at(&p);
        check(&db);
        let c = raw(&p);
        assert_eq!(table_cols(&c, "rulebook_assigns"), ASSIGN_COLS);
        assert_eq!(table_cols(&c, "review_calls"), REVIEW_CALL_COLS);
    }

    fn assign_row(id: &str, target: &str, rulebook: Option<&str>) -> Row8 {
        Row8::Assign(AssignRow {
            id: id.into(),
            project: "p1".into(),
            target: target.into(),
            rulebook: rulebook.map(Into::into),
            by: "page:1".into(),
            at: "t".into(),
        })
    }

    // 44 (2.2 §1, aeb5c r2 L1) a plan's rows are written with the request in one transaction,
    // read in it; a refusal writes none of them; the same key again is the first answer and
    // the plan is not asked again; the rows are only added and have their event
    #[test]
    fn a_plans_rows_are_written_together_or_not_at_all() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        let w = db
            .plan_write(
                key("a1", "a1"),
                keep,
                |snap| {
                    assert_eq!(snap.items.len(), 1, "reason: not_read_in_the_transaction");
                    Ok(vec![assign_row("as1", "i1", Some(RULEBOOK_FAST))])
                },
                |rows| format!("{}", rows.len()),
            )
            .expect("write");
        let one = matches!(w, Wrote::New(ref rows) if rows.len() == 1);
        assert!(one, "{w:?}");
        let again = db
            .plan_write(
                key("a1", "a1"),
                keep,
                |_| panic!("reason: plan_asked_again"),
                |_| String::new(),
            )
            .expect("again");
        assert_eq!(again, Wrote::Replayed("1".into()));
        let no = FlowRefused::Answer {
            status: 409,
            body: "{}".into(),
            keep: false,
        };
        let w = db
            .plan_write(key("a2", "a2"), keep, move |_| Err(no), |_| String::new())
            .expect("write");
        let no = matches!(w, Wrote::Refused(FlowRefused::Answer { status: 409, .. }));
        assert!(no, "{w:?}");
        assert!(db.request("page:1", "a2").expect("read").is_none());
        let snap = db.snapshot().expect("snapshot");
        assert_eq!(snap.assigns.len(), 1, "reason: refused_rows_written");
        assert_eq!(snap.assigns[0].rulebook.as_deref(), Some(RULEBOOK_FAST));
        let un = db.unjournaled().expect("unjournaled");
        let ev = "dev-flow:rulebook_assigns:as1";
        assert!(un.iter().any(|u| u.event_id() == ev));
        drop(db);
        let c = raw(&p);
        let up = c.execute("UPDATE rulebook_assigns SET rulebook = NULL", []);
        assert!(refused(up));
    }

    // 45 (2.2 §2, 18992 L1) a done's move decided on the rest of its small item is written only
    // while that is still so, read in its own transaction; a small item's review round is sent
    // once; the step's ai_lang and its 補審 are kept with it
    #[test]
    fn a_unit_move_is_refused_when_the_unit_changed_and_a_round_is_sent_once() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        added(add(&db, new_item("i2", None)));
        let mv = |id: &str, item: &str, from: &str, to: &str, after: Option<&str>| StepWrite {
            after: after.map(Into::into),
            step: StepRow {
                item: item.into(),
                ..step_row(id, from, to, None)
            },
            close: Vec::new(),
            open: Vec::new(),
            lang: Some("en".into()),
            own: None,
            backfill: None,
            gate: None,
            tested: None,
            over: Vec::new(),
        };
        for (id, item) in [("a1", "i1"), ("b1", "i2")] {
            let first = mv(id, item, "claim", "code", None);
            assert!(db.move_step(first).expect("move"));
        }
        assert_eq!(db.step_lang("a1").expect("read").as_deref(), Some("en"));
        let at = |item: &str, step: &str| vec![(item.to_owned(), Some(step.to_owned()))];
        // i1 hands in while i2's last step is b1: still so, written
        let mut first = mv("a2", "i1", "code", "lookback", Some("a1"));
        first.gate = Some(UnitGate {
            others: at("i2", "b1"),
            call: None,
        });
        assert!(db.move_step(first).expect("move"));
        // i2 decided on i1's a1 before i1's a2 was written: refused, nothing written
        let mut late = mv("b2", "i2", "code", "lookback", Some("b1"));
        late.gate = Some(UnitGate {
            others: at("i1", "a1"),
            call: None,
        });
        assert!(
            !db.move_step(late).expect("move"),
            "reason: gate_not_read_again"
        );
        // decided again on what is there: all handed in, the review sent once
        let call = ReviewCall {
            unit: "m1".into(),
            cell: "review_other".into(),
            round: "r1".into(),
            step: "b3".into(),
            at: "t".into(),
        };
        let mut last = mv("b3", "i2", "code", "review_other", Some("b1"));
        last.gate = Some(UnitGate {
            others: at("i1", "a2"),
            call: Some(call.clone()),
        });
        last.backfill = Some("bf1".into());
        assert!(db.move_step(last).expect("move"));
        let mut twice = mv("a3", "i1", "lookback", "review_other", Some("a2"));
        twice.gate = Some(UnitGate {
            others: at("i2", "b3"),
            call: Some(call),
        });
        assert!(
            !db.move_step(twice).expect("move"),
            "reason: round_sent_twice"
        );
        let calls = db.review_calls("m1").expect("read");
        assert_eq!(calls, vec![("review_other".to_owned(), "r1".to_owned())]);
        let snap = db.snapshot().expect("snapshot");
        let want = vec![("b3".to_owned(), "bf1".to_owned())];
        assert_eq!(snap.backfill_steps, want);
    }

    fn lookback_row(id: &str, status: &str) -> LookbackRow {
        LookbackRow {
            id: id.into(),
            task: "i1".into(),
            run: "task:i1".into(),
            who: "seat_a".into(),
            done_pct: 50,
            others_now_json: "[]".into(),
            others_moved_json: "[]".into(),
            unread_ids_json: "[\"m1\"]".into(),
            adjust: "不用改,因為別席沒動到這裡".into(),
            suggestions_json: "[]".into(),
            no_suggestions: true,
            read_json: "[{\"id\":\"m1\",\"rev\":2,\"how\":\"回了\"}]".into(),
            closed_ids_json: "[\"m1\"]".into(),
            failed_ids_json: "[]".into(),
            status: status.into(),
            summary: "這一格做完了,下一個任務照原計畫做".into(),
            at: "2026-12-11T09:00:00.000Z".into(),
        }
    }

    /// FLOW 3.2.3 §2: a 回頭看單 is written once with its key; the same key gives the first
    /// answer and writes nothing; a row is never changed or deleted, only marked journaled.
    #[test]
    fn a_lookback_is_written_once_and_only_marked_journaled_after() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        let k = || key("lb1", "h1");
        let w = db
            .add_lookback(
                lookback_row("dfl_1", LOOKBACK_PARTIAL),
                Vec::new(),
                k(),
                |r| r.id.clone(),
            )
            .expect("write");
        assert!(matches!(w, Wrote::New(_)), "reason: not_written");
        let again = db
            .add_lookback(lookback_row("dfl_2", LOOKBACK_OK), Vec::new(), k(), |r| {
                r.id.clone()
            })
            .expect("again");
        assert!(
            matches!(again, Wrote::Replayed(ref a) if a == "dfl_1"),
            "reason: key_not_kept {again:?}"
        );
        let rows = db.lookbacks_of("i1").expect("read");
        assert_eq!(rows.len(), 1, "reason: written_twice");
        assert_eq!(rows[0], lookback_row("dfl_1", LOOKBACK_PARTIAL));
        assert_eq!(db.lookbacks_by("seat_a").expect("by").len(), 1);
        assert!(db.lookback("dfl_1").expect("one").is_some());
        let un = db.unjournaled().expect("unjournaled");
        assert!(un
            .iter()
            .any(|u| u.table == FlowTable::Lookbacks && u.id == "dfl_1"));
        assert!(db
            .mark_journaled(FlowTable::Lookbacks, "dfl_1".into())
            .expect("mark"));
        drop(db);
        let c = raw(&p);
        assert!(refused(c.execute("UPDATE lookbacks SET status = 'ok'", [])));
        assert!(refused(c.execute("UPDATE lookbacks SET journaled = 0", [])));
        assert!(refused(c.execute("DELETE FROM lookbacks", [])));
        assert!(refused(c.execute(
            "INSERT OR REPLACE INTO lookbacks SELECT * FROM lookbacks",
            []
        )));
    }

    /// FLOW 3.2.3 §2 ([`V_LOOKBACKS`] its own step): a file one version before, with rows, is
    /// brought up with `lookbacks` and nothing else changed; its rows stay as they were.
    #[test]
    fn a_file_before_lookbacks_gets_the_table_and_keeps_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        let before = db.item("i1").expect("read").expect("item");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_LOOKBACKS).expect("drop");
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_LOOKBACKS - 1)
            .expect("back one");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "lookbacks"), LOOKBACK_COLS);
        assert_eq!(
            db.item("i1").expect("read").expect("item"),
            before,
            "reason: rows_changed"
        );
        assert!(db.lookbacks_of("i1").expect("read").is_empty());
    }

    // ---- FLOW 4.1: the talk, its points and the draft (version V_DRAFTS) ----

    // DS1 (4.1 §4, 18992 r1 N1) a version 6 file opens at the last version (past V_DRAFTS) with
    // the four tables and their triggers, its rows kept, versions 7 to 9's tables made on the way
    #[test]
    fn a_version_6_file_comes_to_the_drafts_version_with_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_V7).expect("no 7 to 9 tables");
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", 6).expect("back to 6");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "rulebook_versions"), VERSION_COLS);
        assert_eq!(table_cols(&c, "review_calls"), REVIEW_CALL_COLS);
        assert_eq!(table_cols(&c, "lookbacks"), LOOKBACK_COLS);
        assert_eq!(table_cols(&c, "project_threads"), TALK_COLS);
        assert_eq!(table_cols(&c, "points"), POINT_COLS);
        assert_eq!(table_cols(&c, "drafts"), DRAFT_COLS);
        assert_eq!(table_cols(&c, "draft_locks"), LOCK_COLS);
        for t in ["project_threads", "points", "drafts", "draft_locks"] {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(
                reuse.contains("append_only"),
                "reason: no_reuse_trigger {t}"
            );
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
        assert_eq!(
            second.expect("again"),
            Put::Refused(TalkRefused::DraftLocked)
        );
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
        assert!(refused(
            c.execute("UPDATE project_threads SET collector = 'b'", [])
        ));
        assert!(refused(c.execute("UPDATE drafts SET rows_json = 'x'", [])));
        assert!(refused(c.execute("DELETE FROM draft_locks", [])));
        assert!(refused(c.execute(
            "INSERT INTO draft_locks (id, project, version, sha256, who, at, journaled)
             VALUES ('dd1', 'p1', 1, 'sha-0', 'person', 't2', 0)",
            []
        )));
    }

    // ---- the versions after 6, merged (18992 N1, aeb5c 3.2.3 M1) ----

    // 18992 N1: each version after 6 has its own name and number, rising in the order the steps
    // run, and FLOW_SCHEMA is the last; two branches taking one number turns this red
    #[test]
    fn the_named_versions_rise_and_flow_schema_is_the_last() {
        let named = [
            6,
            V_RULEBOOKS,
            V_RULEBOOK_OF,
            V_LOOKBACKS,
            V_DRAFTS,
            V_RESOURCE_MORE,
            V_PROPOSALS,
            V_SPLIT,
            V_SUMMARY,
            V_FOUR,
            V_CLEAN_DUE,
            V_GRAPH,
            V_COUNCIL,
            V_CUSTOM,
            V_DRY,
            V_REPORT,
            V_CALLS,
            V_NOTES,
            V_ROUNDS,
            V_FOLDERS,
            V_ITEM_INDEXES,
            V_TESTERS,
            V_RUN_ASIDES,
        ];
        for w in named.windows(2) {
            assert!(w[0] < w[1], "reason: version_not_rising {w:?}");
        }
        let last = named.iter().max();
        assert_eq!(last, Some(&FLOW_SCHEMA), "reason: schema_not_the_last");
        for t in &APPEND_ONLY {
            let known = t.since <= 6 || named.contains(&t.since);
            assert!(known, "reason: since_not_a_named_version {}", t.table);
        }
        let src = include_str!("flow.rs");
        let step = |n: &str| src.find(&format!("    if from < {n} {{\n")).expect(n);
        let names = [
            "V_RULEBOOKS",
            "V_RULEBOOK_OF",
            "V_LOOKBACKS",
            "V_DRAFTS",
            "V_RESOURCE_MORE",
            "V_PROPOSALS",
            "V_SPLIT",
            "V_SUMMARY",
            "V_FOUR",
            "V_CLEAN_DUE",
            "V_GRAPH",
            "V_COUNCIL",
            "V_CUSTOM",
            "V_DRY",
            "V_REPORT",
            "V_CALLS",
            "V_NOTES",
            "V_ROUNDS",
            "V_FOLDERS",
            "V_ITEM_INDEXES",
            "V_TESTERS",
            "V_RUN_ASIDES",
        ];
        let at = names.map(step);
        for w in at.windows(2) {
            assert!(w[0] < w[1], "reason: steps_out_of_order");
        }
    }

    /// A file made as version `to` (7 or 8) made it: version 6's file, then only the steps up to
    /// `to`, run here as `migrate` runs them, so the built-in rulebooks of those steps are in it.
    fn file_at(p: &Path, to: i64) {
        let db = open_at(p);
        with_item(&db);
        drop(db);
        let mut c = raw(p);
        c.execute_batch(DROP_V7).expect("no 7 to 9 tables");
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        let tx = c.transaction().expect("tx");
        tx.execute_batch(TABLES_V7).expect("7");
        triggers_of(&tx, V_RULEBOOKS).expect("7 triggers");
        builtin_rulebooks(&tx).expect("7 rows");
        if to >= V_RULEBOOK_OF {
            tx.execute_batch(TABLES_V8).expect("8");
            triggers_of(&tx, V_RULEBOOK_OF).expect("8 triggers");
            builtin_more(&tx).expect("8 rows");
        }
        tx.pragma_update(None, "user_version", to).expect("set");
        tx.commit().expect("commit");
    }

    // aeb5c 3.2.3 M1: a file that has 2.1's (7) or 2.2's (8) rulebook tables already comes to
    // FLOW_SCHEMA with every table and its triggers, its rows kept and no built-in written twice
    #[test]
    fn a_file_with_the_rulebook_tables_comes_to_the_last_version_with_every_table() {
        for to in [V_RULEBOOKS, V_RULEBOOK_OF] {
            let d = tempfile::tempdir().expect("tempdir");
            let p = d.path().join(FLOW_FILE);
            file_at(&p, to);
            let db = open_at(&p);
            let c = raw(&p);
            let v: i64 = c
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .expect("version");
            assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded from {to}");
            for t in &APPEND_ONLY {
                let name = t.table;
                assert_eq!(table_cols(&c, name), t.cols, "reason: table {name} {to}");
                let reuse = trigger_sql(&c, &format!("{name}_no_reuse"));
                assert!(reuse.contains("append_only"), "reason: no_reuse {name}");
            }
            let books: i64 = c
                .query_row("SELECT COUNT(*) FROM rulebook_versions", [], |r| r.get(0))
                .expect("count");
            assert_eq!(books, 3, "reason: builtin_written_twice from {to}");
            let kept = db.item("i1").expect("read");
            assert!(kept.is_some(), "reason: rows_lost from {to}");
            assert!(db.lookbacks_of("i1").expect("read").is_empty());
            assert!(db.talk("p1").expect("talk").is_none());
            assert!(db.queue_events().expect("read").is_empty());
            assert!(db.proposals_of("p1").expect("read").is_empty());
        }
    }

    // ---- 乙段 3.4 其餘 (version V_RESOURCE_MORE) ----

    fn queue_row(id: &str, kind: &str, seat: &str) -> QueueRow {
        QueueRow {
            id: id.into(),
            kind: kind.into(),
            lane: "build".into(),
            host: "local".into(),
            project: "p1".into(),
            task: "i1".into(),
            seat: seat.into(),
            urgent: false,
            said: None,
            word: None,
            wrote_by: seat.into(),
            at_ms: 1,
            at: "2026-12-12T09:00:00.000Z".into(),
        }
    }

    /// 3.4 其餘 (18992 L2): the queue is its events, added only while the last one is the one
    /// read (a stale write is refused, nothing of it kept); a bypass keeps a class id; the
    /// coordinator list in force is the last one set; each of the five tables refuses UPDATE
    /// and DELETE; a version 6 file gets the five tables when it opens and keeps its rows.
    #[test]
    fn the_queue_is_its_events_and_a_version_6_file_gets_the_five_tables() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        let a = queue_row("q1", Q_JOIN, "seat_a1");
        assert!(db.add_queue_events(vec![a], None).expect("join a"));
        let b = queue_row("q2", Q_JOIN, "seat_b1");
        assert!(
            !db.add_queue_events(vec![b.clone()], None).expect("stale"),
            "reason: stale_queue_write_kept"
        );
        let turn = queue_row("q3", Q_TURN, "seat_a1");
        let two = vec![b, turn];
        let wrote = db.add_queue_events(two, Some("q1".into()));
        assert!(wrote.expect("b and turn"));
        let rows = db.queue_events().expect("read");
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["q1", "q2", "q3"], "reason: queue_not_in_order");
        let by = BypassRow {
            id: "b1".into(),
            seat: "seat_b1".into(),
            class: "cargo_test".into(),
            task: None,
            at_ms: 2,
            at: "t".into(),
        };
        db.add_bypass(by.clone()).expect("bypass");
        assert_eq!(db.bypasses(10).expect("read"), [by]);
        assert!(db.coordinators().expect("none").is_empty());
        let one = vec!["seat_a1".to_owned()];
        db.set_coordinators("c1".into(), one, "page:1".into(), "t".into())
            .expect("set");
        let two = vec!["seat_b1".to_owned(), "seat_c1".to_owned()];
        db.set_coordinators("c2".into(), two.clone(), "page:1".into(), "t".into())
            .expect("set again");
        let now = db.coordinators().expect("read");
        assert_eq!(now, two, "reason: not_the_last_list");
        let list = CleanListRow {
            id: "l1".into(),
            seat: "seat_a1".into(),
            root: "/w".into(),
            root_dev: "1".into(),
            root_ino: "2".into(),
            entries: "[]".into(),
            at_ms: 1,
            at: "t".into(),
        };
        db.add_clean_list(list.clone()).expect("list");
        assert_eq!(db.clean_list("l1").expect("read"), Some(list));
        let gone = CleanupRow {
            id: "x1".into(),
            list: "l1".into(),
            seat: "seat_a1".into(),
            name: "target".into(),
            bytes: 64,
            result: "cleaned".into(),
            at: "t".into(),
        };
        db.add_cleanups(vec![gone.clone()]).expect("cleanups");
        assert_eq!(db.cleanups_of("l1").expect("read"), [gone]);
        drop(db);
        let c = raw(&p);
        let five = [
            "queue_events",
            "queue_bypass",
            "coordinators",
            "cleanup_lists",
            "cleanups",
        ];
        for t in five {
            let up = c.execute(&format!("UPDATE {t} SET id = 'x'"), []);
            assert!(refused(up), "{t}");
            let del = c.execute(&format!("DELETE FROM {t}"), []);
            assert!(refused(del), "{t}");
        }
        c.execute_batch(DROP_V7).expect("no 7 to 9 tables");
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
        c.execute_batch(DROP_RESOURCE_MORE).expect("drop");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", 6).expect("back to 6");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "queue_events"), QUEUE_COLS);
        assert_eq!(table_cols(&c, "cleanups"), CLEANUP_COLS);
        assert!(db.queue_events().expect("read").is_empty());
        assert!(db.item("i1").expect("read").is_some(), "reason: rows_lost");
    }

    /// 3.4.5 (afb95 r1 N2): a let_go reads the list, the row it names and the queue, and writes
    /// its row in the same transaction; refused, nothing is written. The read the page could
    /// make on its own sees the same.
    #[test]
    fn a_let_go_reads_and_writes_in_one_transaction() {
        type Out = LetGoOut<i64>;
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let a = queue_row("q1", Q_JOIN, "seat_a1");
        let mut held = queue_row("q2", Q_HELD_LONG, "seat_a1");
        held.wrote_by = "aibd".into();
        assert!(db.add_queue_events(vec![a, held], None).expect("rows"));
        let list = vec!["seat_d1".to_owned()];
        let by = "page:1".to_owned();
        db.set_coordinators("c1".into(), list.clone(), by, "t".into())
            .expect("set");
        let no = db.let_go_in_one("q2".into(), |seen: &LetGoSeen| -> Out {
            assert_eq!(seen.coordinators, ["seat_d1"]);
            let kind = seen.held.as_ref().map(|h| h.kind.clone());
            assert_eq!(kind.as_deref(), Some(Q_HELD_LONG));
            assert_eq!(seen.last.as_deref(), Some("q2"));
            Err("not_now")
        });
        assert_eq!(no.expect("read"), Err("not_now"));
        let rows = db.queue_events().expect("read");
        assert_eq!(rows.len(), 2, "reason: refused_wrote");
        let go = queue_row("q3", Q_LET_GO, "seat_a1");
        let wrote = db.let_go_in_one("q2".into(), move |seen: &LetGoSeen| -> Out {
            assert_eq!(seen.rows.len(), 2);
            Ok((go, 7))
        });
        let (row, n) = wrote.expect("write").expect("let go");
        assert_eq!((row.id.as_str(), n), ("q3", 7));
        let rows = db.queue_events().expect("read");
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["q1", "q2", "q3"], "reason: let_go_not_written");
        let seen = db.let_go_seen("q9".into()).expect("seen");
        assert_eq!(seen.held, None);
        assert_eq!(seen.last.as_deref(), Some("q3"));
        assert_eq!(seen.coordinators, list);
    }

    // ---- version 12 (3.3.5 做法 r3 §6, §8) ----

    /// What a file below [`V_PROPOSALS`] does not have (FLOW 3.3.5); every older-file test takes
    /// it away with the older versions' tables.
    const DROP_PROPOSALS: &str = "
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
        estimated_under(db, id, rev, who, &format!("e-{id}-{rev}-{who}"))
    }

    /// An estimate sent under the key `k` (its id the same as [`estimated`] gives).
    fn estimated_under(db: &FlowDb, id: &str, rev: i64, who: &str, k: &str) -> Wrote<EstimateRow> {
        let e = NewEstimate {
            id: format!("e-{id}-{rev}-{who}"),
            proposal: "q1".into(),
            proposal_rev: rev,
            minutes: 45,
            why: "one file".into(),
            who: who.into(),
        };
        db.estimate(e, key(k, k), keep, |r| r.id.clone())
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
        c.execute_batch(DROP_V7).expect("no 7 to 9 tables");
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", 6).expect("back to 6");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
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
        c.execute_batch(DROP_V7).expect("no 7 to 9 tables");
        c.execute_batch(DROP_DRAFTS).expect("no drafts tables");
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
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
        c.execute_batch("DROP TABLE estimates;")
            .expect("out of the way");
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
        // a new send under its own key: the key of the rev 1 estimate would replay its answer
        let stale = estimated_under(&db, "q1", 1, "s1", "e-late");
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
        assert!(matches!(
            proposed(&db, proposal("q1", "i1"), "k1"),
            Wrote::New(_)
        ));
        assert!(matches!(estimated(&db, "q1", 1, "s1"), Wrote::New(_)));
        assert!(matches!(estimated(&db, "q1", 1, "s3"), Wrote::New(_)));
        let shown_before = accepted(&db, 1, "e-q1-1-s1", "a1");
        assert_eq!(shown_before, Wrote::Refused(FlowRefused::NotEstimated));
        role(&db, "r3", Role::Write, "s3", false);
        let taken_off = accepted(&db, 1, "e-q1-1-s3", "a2");
        assert_eq!(taken_off, Wrote::Refused(FlowRefused::NotEstimated));
        assert_eq!(
            items_now(&db),
            ["i1"],
            "reason: written_for_another_estimate"
        );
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

    /// 2.2 §4 (18992 2.2 page N): a copy's note names its source (`copy:<id>`) and reads back;
    /// `copy` alone is a copy from none; any other note is no copy.
    #[test]
    fn a_copys_note_names_its_source_and_reads_back() {
        let note = copy_note("rb_pear");
        assert_eq!(note, "copy:rb_pear");
        assert!(is_copy_note(&note));
        assert_eq!(
            copy_source(&note),
            Some("rb_pear"),
            "reason: source_not_read"
        );
        assert!(is_copy_note(NOTE_COPY), "reason: old_copy_not_a_copy");
        assert_eq!(
            copy_source(NOTE_COPY),
            None,
            "reason: old_copy_names_a_source"
        );
        for other in ["", "edit", "copyx", "restore:copy:rb_pear"] {
            assert!(!is_copy_note(other), "reason: not_a_copy {other}");
            assert_eq!(copy_source(other), None, "reason: source_of {other}");
        }
    }

    // ---- FLOW 5.1.1-5.1.3: the breakdown, its order and 先不做 (version V_SPLIT) ----

    /// What a file below [`V_SPLIT`] does not have (FLOW 5.1); every older-file test takes it
    /// away with the older versions' tables.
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
        DROP TRIGGER project_breakers_no_reuse; DROP TABLE project_breakers;";

    // DSS1 (5.1 §4, 18992 r1 §4) a version 10 file (4.1's) opens at V_SPLIT with the five
    // tables and their triggers, its rows kept: 11 and 12 come on the way (the 3.4 and 3.3.5
    // tables there too)
    #[test]
    fn a_version_10_file_comes_to_the_split_version_with_every_table() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_RESOURCE_MORE).expect("no 3.4 tables");
        c.execute_batch(DROP_PROPOSALS)
            .expect("no version 12 tables");
        c.execute_batch(DROP_SPLIT).expect("no split tables");
        c.execute_batch(DROP_SUMMARY).expect("no summary tables");
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_DRAFTS)
            .expect("back to 10");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "queue_events"), QUEUE_COLS);
        assert_eq!(table_cols(&c, "proposals"), PROPOSAL_COLS);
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
            assert!(
                reuse.contains("append_only"),
                "reason: no_reuse_trigger {t}"
            );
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
            breaker_row: None,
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

    fn bd_hash(text: &str) -> String {
        format!("h:{text}")
    }

    /// The talk (collector `seat:a`) and its draft version 1 confirmed: what a breakdown is
    /// read against in its own write (afb95 REVIEW ef01b0ff7 L1).
    fn split_ready(db: &FlowDb) {
        let w = db.open_talk(talk_row("pt1", "seat:a"), key("t1", "t1"), talk_done);
        assert!(matches!(w.expect("talk"), Put::New(_)));
        let d = DraftRow {
            id: "dd1".into(),
            project: "p1".into(),
            version: 0,
            rows_json: String::new(),
            sha256: String::new(),
            made_at: "t".into(),
            lock: None,
        };
        let made = db.make_draft(d, key("d1", "d1"), draft_built, draft_done);
        assert!(matches!(made.expect("make"), Put::New(_)));
        let lock = DraftLock {
            who: "person".into(),
            at: "t".into(),
        };
        let one = "sha-0".to_owned();
        let locked = db.lock_draft("p1".into(), 1, one, lock, key("l1", "l1"), draft_done);
        assert!(matches!(locked.expect("lock"), Put::New(_)));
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
        split_ready(&db);
        let b1 = breakdown("b1", four("a"));
        let w = db
            .submit_breakdown(b1, key("s1", "s1"), keep, bd_hash, bd_done)
            .expect("submit");
        let b1 = match w {
            Wrote::New(b) => b,
            other => panic!("reason: not_written {other:?}"),
        };
        assert_eq!(b1.version, 1);
        assert_eq!(tree_ids(&db), ["ao", "am", "as", "at"]);
        let b2 = breakdown("b2", four("b"));
        let w2 = db
            .submit_breakdown(b2, key("s2", "s2"), keep, bd_hash, bd_done)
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
        let b3 = breakdown("b3", four("c"));
        let w3 = db
            .submit_breakdown(b3, key("s3", "s3"), keep, bd_hash, bd_done)
            .expect("third");
        assert_eq!(w3, Wrote::Refused(FlowRefused::AlreadyStarted));
        assert!(db.breakdown("p1", 3).expect("read").is_none());
        assert!(
            db.item("co").expect("read").is_none(),
            "reason: half_written"
        );
        let c = raw(&p);
        let events: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM breakdowns WHERE journaled = 0",
                [],
                |r| r.get(0),
            )
            .expect("count");
        assert_eq!(events, 2, "reason: one_row_a_breakdown");
    }

    fn broken_down_as(db: &FlowDb, v: &str) {
        let b = breakdown(&format!("b-{v}"), four(v));
        let k = format!("s-{v}");
        let w = db
            .submit_breakdown(b, key(&k, &k), keep, bd_hash, bd_done)
            .expect("submit");
        assert!(matches!(w, Wrote::New(_)), "reason: not_broken_down");
    }

    fn writes(db: &FlowDb, item: &str, seat: &str) {
        let r = NewRole {
            id: format!("r-{item}"),
            item: item.into(),
            role: Role::Write,
            seat: seat.into(),
            active: true,
            set_by: "page:1".into(),
            at: "t".into(),
        };
        let k = format!("r-{item}");
        let w = db.assign(r, key(&k, &k), keep, |r| r.id.clone());
        assert!(matches!(w.expect("assign"), Wrote::New(_)));
    }

    fn broken_db() -> (tempfile::TempDir, FlowDb) {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        db.create_project(project("p1"), request("kp", "hp"))
            .expect("project");
        split_ready(&db);
        broken_down_as(&db, "a");
        (d, db)
    }

    // DLY4 (3.3.6; aeb5c r1 M2) in a broken-down tree a task is proposed under a small item (the
    // third layer) only, and once accepted it is in the tree now
    #[test]
    fn a_task_accepted_into_a_broken_down_tree_is_in_the_tree_now() {
        let (_d, db) = broken_db();
        for (n, at) in ["ao", "am", "at"].into_iter().enumerate() {
            let w = proposed(&db, proposal(&format!("w{n}"), at), &format!("w{n}"));
            let no = Wrote::Refused(FlowRefused::NotSmallItem);
            assert_eq!(w, no, "reason: proposed_under {at}");
        }
        writes(&db, "as", "s1");
        let w = proposed(&db, proposal("q1", "as"), "k1");
        assert!(matches!(w, Wrote::New(_)), "reason: small_item_refused");
        assert!(matches!(estimated(&db, "q1", 1, "s1"), Wrote::New(_)));
        let Wrote::New(task) = accepted(&db, 1, "e-q1-1-s1", "a1") else {
            panic!("reason: not_accepted");
        };
        assert_eq!((task.parent.as_deref(), task.level), (Some("as"), 4));
        assert!(
            tree_ids(&db).contains(&task.id),
            "reason: accepted_and_not_in_the_tree"
        );
        assert!(matches!(claim_on(&db, "c1", &task.id), Wrote::New(_)));
    }

    // DLY5 (3.3.6; aeb5c r1 M2) broken down again, what was proposed under the old small item
    // is accepted, changed and added to no more, and nothing is written
    #[test]
    fn a_proposal_of_an_older_breakdown_writes_nothing() {
        let (_d, db) = broken_db();
        writes(&db, "as", "s1");
        assert!(matches!(
            proposed(&db, proposal("q1", "as"), "k1"),
            Wrote::New(_)
        ));
        assert!(matches!(estimated(&db, "q1", 1, "s1"), Wrote::New(_)));
        broken_down_as(&db, "b");
        let old = accepted(&db, 1, "e-q1-1-s1", "a1");
        assert_eq!(
            old,
            Wrote::Refused(FlowRefused::NotCurrent),
            "reason: accepted_into_the_old_tree"
        );
        let more = proposed(&db, proposal("q2", "as"), "k2");
        assert_eq!(
            more,
            Wrote::Refused(FlowRefused::NotCurrent),
            "reason: proposed_into_the_old_tree"
        );
        let task = db.item(&item_of_proposal("q1")).expect("read");
        assert!(task.is_none(), "reason: written_all_the_same");
        assert_eq!(tree_ids(&db), ["bo", "bm", "bs", "bt"]);
    }

    // DLY6 (3.3.6; aeb5c r2 L2) a small item of a broken-down tree with no task yet is claimed
    // by nobody; a task added under it is
    #[test]
    fn an_empty_small_item_of_a_broken_down_tree_is_not_claimed() {
        let (_d, db) = broken_db();
        added(add(&db, new_item("e", Some("am"))));
        assert_eq!(
            claim_on(&db, "c1", "e"),
            Wrote::Refused(FlowRefused::EmptySmallItem),
            "reason: an_empty_small_item_claimed"
        );
        added(add(&db, new_item("f", Some("e"))));
        assert!(matches!(claim_on(&db, "c2", "f"), Wrote::New(_)));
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
        assert!(refused(
            c.execute("DELETE FROM item_marks WHERE id = 'm1'", [])
        ));
        assert!(refused(c.execute(
            "UPDATE item_marks SET value = 'x' WHERE id = 'm1'",
            []
        )));
    }

    // ---- FLOW 5.2: the summary and the team (version V_SUMMARY) ----

    /// What a file below [`V_SUMMARY`] does not have (FLOW 5.2); every older-file test takes it
    /// away with the older versions' tables.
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
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_SPLIT)
            .expect("back to 13");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        const { assert!(V_SUMMARY < FLOW_SCHEMA) };
        assert_eq!(table_cols(&c, "summary_rounds"), SUMMARY_ROUND_COLS);
        assert_eq!(table_cols(&c, "summary_findings"), FINDING_COLS);
        assert_eq!(table_cols(&c, "summaries"), SUMMARY_COLS);
        assert_eq!(table_cols(&c, "summary_goes"), GO_COLS);
        assert_eq!(table_cols(&c, "team_plans"), PLAN_COLS);
        for t in SUMMARY_TABLES {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(
                reuse.contains("append_only"),
                "reason: no_reuse_trigger {t}"
            );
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
        assert!(
            !hear(row("h2", "u1", "claude", ENDED_READING)),
            "reason: read_twice"
        );
        assert!(hear(row("h3", "u1", "claude", ENDED_REPLIED)));
        assert!(
            !hear(row("h4", "u1", "claude", ENDED_TIMEOUT)),
            "reason: ended_twice"
        );
        assert!(hear(row("h5", "u1", "grok", ENDED_NOT_OPENED)));
        assert_eq!(db.summary_findings("u1").expect("rows").len(), 3);
        // the order changes while the round runs: the summary keeps both tree_revs
        split_ready(&db);
        let b1 = breakdown("b1", four("a"));
        db.submit_breakdown(b1, key("s1", "s1"), keep, bd_hash, bd_done)
            .expect("submit");
        let s = db.finish_summary(finished("z1", "u1")).expect("finish");
        let s = s.expect("reason: no_summary");
        assert_eq!(s.tree_rev, rev);
        assert!(s.tree_rev_end > rev, "reason: end_rev_not_read");
        assert!(db
            .finish_summary(finished("z2", "u1"))
            .expect("again")
            .is_none());
        assert!(
            !hear(row("h6", "u1", "grok", ENDED_REPLIED)),
            "reason: after_summary"
        );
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

    // DWK-S1 (做法 沒做過的站不標做完 r2) a station is walked when it has been: a talk with nothing
    // said is none, a draft not confirmed is the talk's alone
    #[test]
    fn a_station_is_walked_by_what_was_done_there() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        for (id, k) in [("p1", "k1"), ("p2", "k2"), ("p3", "k3")] {
            db.create_project(project(id), request(k, k))
                .expect("project");
        }
        let walked = |id: &str| {
            let w = db.walked(id).expect("walked");
            [w.talk, w.draft, w.split, w.team]
        };
        assert_eq!(walked("p1"), [false; 4], "reason: walked_and_nothing_done");
        let mut t = talk_row("pt2", "seat:a");
        t.project = "p2".into();
        let w = db.open_talk(t, key("t2", "t2"), talk_done);
        assert!(matches!(w.expect("talk"), Put::New(_)));
        assert_eq!(walked("p2"), [false; 4], "reason: a_talk_with_nothing_said");
        let c = raw(&p);
        c.execute(
            "INSERT INTO points (id, rev, project, text, state, source, who, at)
             VALUES ('pp1', 1, 'p2', 'x', 'open', 'human_page', 'page:1', 't')",
            [],
        )
        .expect("point");
        assert_eq!(walked("p2"), [true, false, false, false]);
        c.execute(
            "INSERT INTO drafts (id, project, version, rows_json, sha256, made_at)
             VALUES ('pd1', 'p3', 1, '[]', 'x', 't')",
            [],
        )
        .expect("draft");
        assert_eq!(
            walked("p3"),
            [true, false, false, false],
            "reason: a_draft_not_confirmed"
        );
        split_ready(&db);
        assert_eq!(walked("p1"), [true, true, false, false]);
        let b = breakdown("b1", four("a"));
        db.submit_breakdown(b, key("s1", "s1"), keep, bd_hash, bd_done)
            .expect("submit");
        assert_eq!(walked("p1"), [true, true, true, false]);
        assert_eq!(walked("p2"), [true, false, false, false]);
    }

    // DWK-S2 (afb95 r1 L2, 18992 r2 N1-N3) a team an AI proposed is walked once somebody is named
    // to write from the first plan on, the same millisecond too; named before it, or to review, is
    // not. Taken off since, or broken down again, it was all the same
    #[test]
    fn a_team_is_walked_once_somebody_was_named_to_write() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        db.create_project(project("p1"), request("kp", "hp"))
            .expect("project");
        split_ready(&db);
        let split = |id: &str, v: &str| {
            let b = breakdown(id, four(v));
            let w = db.submit_breakdown(b, key(id, id), keep, bd_hash, bd_done);
            assert!(matches!(w.expect("submit"), Wrote::New(_)));
        };
        split("b1", "a");
        let at = |ms: &str| format!("2026-12-11T09:00:00.{ms}Z");
        let name = |id: &str, role: Role, seat: &str, active: bool, ms: &str| {
            let r = NewRole {
                id: id.into(),
                item: "at".into(),
                role,
                seat: seat.into(),
                active,
                set_by: "page:1".into(),
                at: at(ms),
            };
            let w = db.assign(r, key(id, id), keep, |r| r.id.clone());
            assert!(matches!(w.expect("assign"), Wrote::New(_)), "{id}");
        };
        let team = || db.walked("p1").expect("walked").team;
        name("r1", Role::Write, "seat_a", true, "000");
        assert!(!team(), "reason: no_plan");
        for (id, ms) in [("e1", "001"), ("e2", "009")] {
            let mut p = plan(id, true);
            p.at = at(ms);
            let w = db.plan_team(p, key(id, id), keep, |t| t.id.clone());
            assert!(matches!(w.expect("plan"), Wrote::New(_)));
        }
        assert!(!team(), "reason: an_ai_proposed_it");
        name("r2", Role::Review, "seat_b", true, "002");
        assert!(!team(), "reason: a_reviewer_writes");
        name("r3", Role::Write, "seat_c", true, "001");
        assert!(team(), "reason: the_same_millisecond");
        name("r4", Role::Write, "seat_c", false, "005");
        name("r5", Role::Write, "seat_a", false, "005");
        assert!(team(), "reason: taken_off_and_never_was");
        split("b2", "b");
        assert!(team(), "reason: broken_down_again_and_never_was");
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
        assert!(refused(
            c.execute("UPDATE team_plans SET plan_json = 'x'", [])
        ));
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

    // ---- FLOW 6.2: the four features (version V_FOUR) ----

    /// What a file below [`V_FOUR`] does not have (FLOW 6.2); every older-file test takes it out
    /// too.
    const DROP_FOUR: &str = "
        DROP TRIGGER waits_no_update; DROP TRIGGER waits_no_delete;
        DROP TRIGGER waits_no_reuse; DROP TABLE waits;
        DROP TRIGGER wait_answers_no_update; DROP TRIGGER wait_answers_no_delete;
        DROP TRIGGER wait_answers_no_reuse; DROP TABLE wait_answers;
        DROP TRIGGER usage_counts_no_update; DROP TRIGGER usage_counts_no_delete;
        DROP TRIGGER usage_counts_no_reuse; DROP TABLE usage_counts;
        DROP TRIGGER rollbacks_no_update; DROP TRIGGER rollbacks_no_delete;
        DROP TRIGGER rollbacks_no_reuse; DROP TABLE rollbacks;
        DROP TRIGGER rollback_ends_no_update; DROP TRIGGER rollback_ends_no_delete;
        DROP TRIGGER rollback_ends_no_reuse; DROP TABLE rollback_ends;";

    const FOUR_TABLES: [&str; 5] = [
        "waits",
        "wait_answers",
        "usage_counts",
        "rollbacks",
        "rollback_ends",
    ];

    // DFF-S1 (6.2 §5) a version 14 file (5.2's) opens at FLOW_SCHEMA with V_FOUR's five tables
    // and their triggers, its rows kept (6.3's step V_CLEAN_DUE runs after it)
    #[test]
    fn a_version_14_file_comes_to_the_four_version_with_every_table() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_SUMMARY)
            .expect("back to 14");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        const { assert!(V_FOUR < FLOW_SCHEMA) };
        assert_eq!(table_cols(&c, "waits"), WAIT_COLS);
        assert_eq!(table_cols(&c, "wait_answers"), WAIT_ANSWER_COLS);
        assert_eq!(table_cols(&c, "usage_counts"), USAGE_COLS);
        assert_eq!(table_cols(&c, "rollbacks"), ROLLBACK_COLS);
        assert_eq!(table_cols(&c, "rollback_ends"), ROLLBACK_END_COLS);
        for t in FOUR_TABLES {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(
                reuse.contains("append_only"),
                "reason: no_reuse_trigger {t}"
            );
        }
        assert_eq!(db.projects().expect("list").len(), 1, "reason: rows_lost");
        assert!(db.waits_of("p1").expect("waits").is_empty());
        assert!(db.rollback_running("p1").expect("read").is_none());
    }

    fn a_wait(id: &str, key: &str, words: &str) -> WaitRow {
        WaitRow {
            id: id.into(),
            project: "p1".into(),
            item: Some("i1".into()),
            kind: WAIT_SMALL_GROWN.into(),
            key: key.into(),
            content_json: words.into(),
            content_sha256: sha256_hex(words),
            step_json: None,
            made_at: "t".into(),
        }
    }

    fn an_answer(id: &str, wait: &str, words: &str, answer: &str) -> WaitAnswerRow {
        WaitAnswerRow {
            id: id.into(),
            wait: wait.into(),
            answer: answer.into(),
            content_sha256: sha256_hex(words),
            by: "page:1".into(),
            at: "t".into(),
        }
    }

    // DFF-S2 (6.2.4) the same question twice is one row; asked again with other words it is a
    // new row and only that one is answered; an answer with the old words is wait_changed; a
    // second answer is wait_answered; 照小事繼續 is remembered for the task
    #[test]
    fn a_wait_is_answered_once_with_the_words_it_says_now() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let (w1, new) = db.put_wait(a_wait("w1", "small:i1", "a")).expect("put");
        assert!(new);
        let (same, new) = db.put_wait(a_wait("w1b", "small:i1", "a")).expect("put");
        assert!(!new && same.id == w1.id, "reason: the_same_question_twice");
        let (w2, new) = db.put_wait(a_wait("w2", "small:i1", "b")).expect("put");
        assert!(new && w2.id == "w2");
        let views = db.waits_of("p1").expect("waits");
        let open: Vec<&str> = views
            .iter()
            .filter(|v| v.open())
            .map(|v| v.wait.id.as_str())
            .collect();
        assert_eq!(open, ["w2"], "reason: an_older_question_open");
        let answer = |a: WaitAnswerRow, k: &str| {
            db.answer_wait(a, None, key(k, k), keep, |_| "x".into())
                .expect("write")
        };
        assert_eq!(
            answer(an_answer("a1", "w1", "a", SMALL_KEEP), "ka"),
            Wrote::Refused(FlowRefused::WaitChanged),
            "reason: an_older_question_answered"
        );
        assert_eq!(
            answer(an_answer("a2", "w2", "a", SMALL_KEEP), "kb"),
            Wrote::Refused(FlowRefused::WaitChanged),
            "reason: old_words_answered"
        );
        assert!(!db.small_kept("i1").expect("read"));
        let ok = answer(an_answer("a3", "w2", "b", SMALL_KEEP), "kc");
        assert!(matches!(ok, Wrote::New(_)));
        assert_eq!(
            answer(an_answer("a4", "w2", "b", SMALL_KEEP), "kd"),
            Wrote::Refused(FlowRefused::WaitAnswered)
        );
        assert!(
            db.small_kept("i1").expect("read"),
            "reason: keep_not_remembered"
        );
        assert!(db.waits_of("p1").expect("waits").iter().all(|v| !v.open()));
    }

    /// `i1` moved from `from` to `to` after its step `after`.
    fn a_move(id: &str, after: Option<&str>, from: &str, to: &str) -> StepWrite {
        StepWrite {
            after: after.map(Into::into),
            step: step_row(id, from, to, None),
            close: Vec::new(),
            open: Vec::new(),
            lang: None,
            own: None,
            backfill: None,
            gate: None,
            tested: None,
            over: Vec::new(),
        }
    }

    // DFF-S7 (6.2.2 §2.1, aeb5c 6.2 M1) no step of the project moves while a rollback runs,
    // whatever way in asked it: every step is written by `move_in`, which reads the lock in the
    // step's own transaction; it moves once the rollback ended
    #[test]
    fn no_step_moves_while_a_rollback_runs() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let r = db.begin_rollback(a_rollback("r1", "p1")).expect("write");
        assert!(r.is_ok(), "precondition: running");
        let on = a_move("s1", None, "claim", "code");
        assert!(
            !db.move_step(on.clone()).expect("move"),
            "reason: moved_under_a_rollback"
        );
        assert!(db.last_step("i1").expect("read").is_none());
        assert!(db.end_rollback(an_end("e1", "r1")).expect("end"));
        assert!(db.move_step(on).expect("move"), "reason: lock_left");
        // every step is written in one place
        let code = include_str!("flow.rs").replace("\r\n", "\n");
        let code = code
            .split("\n#[cfg(test)]\nmod tests")
            .next()
            .unwrap_or_default();
        let custom = include_str!("flow/custom.rs");
        let into = ["INSERT INTO ", "steps (id, item"].concat();
        assert_eq!(
            code.matches(&into).count() + custom.matches(&into).count(),
            1,
            "reason: a_step_written_past_the_lock"
        );
    }

    // DFF-S8 (6.2.4, aeb5c 6.2 M3) an answer and the step its wait held are one write: the step
    // not written (its task moved, a rollback runs) leaves the wait open; both or neither
    #[test]
    fn an_answer_is_written_with_the_step_it_moves_or_not_at_all() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        assert!(db
            .move_step(a_move("s1", None, "claim", "code"))
            .expect("s1"));
        db.put_wait(a_wait("w1", "small:i1", "a")).expect("put");
        let say = |id: &str, w: StepWrite, k: &str| {
            let a = an_answer(id, "w1", "a", SMALL_KEEP);
            db.answer_wait(a, Some(w), key(k, k), keep, |_| "x".into())
                .expect("write")
        };
        let open = || db.waits_of("p1").expect("waits").iter().any(|v| v.open());
        let late = a_move("s2", Some("s0"), "code", "review_other");
        assert_eq!(
            say("a1", late, "k1"),
            Wrote::Refused(FlowRefused::StepMoved)
        );
        assert!(open(), "reason: answered_without_its_step");
        let r = db.begin_rollback(a_rollback("r1", "p1")).expect("write");
        assert!(r.is_ok(), "precondition: running");
        let on = a_move("s2", Some("s1"), "code", "review_other");
        assert_eq!(
            say("a2", on.clone(), "k2"),
            Wrote::Refused(FlowRefused::StepMoved)
        );
        let aibd = an_answer("a3", "w1", "a", SMALL_KEEP);
        let got = db.answer_wait_aibd(aibd, Some(on.clone())).expect("write");
        assert!(got.is_none() && open(), "reason: answered_under_a_rollback");
        assert!(db.end_rollback(an_end("e1", "r1")).expect("end"));
        // aeb5c int6 L2: put aside, it is not answered (its step would never be made); back, it is
        let put = |id: &str, action: &str| {
            raw(&d.path().join(FLOW_FILE))
                .execute(
                    "INSERT INTO defers (id, project, item, action, position, who, at)
                     VALUES (?1, 'p1', 'i1', ?2, 0, 'page:1', 't')",
                    params![id, action],
                )
                .expect("defer");
        };
        put("df1", DEFER);
        assert_eq!(
            say("a2", on.clone(), "k2"),
            Wrote::Refused(FlowRefused::StepMoved),
            "reason: answered_while_put_aside"
        );
        assert!(open(), "reason: answered_while_put_aside");
        put("df2", UNDEFER);
        // the same request again after a refusal of the moment: not kept, so it is done now
        match say("a2", on, "k2") {
            Wrote::New(done) => assert!(done.moved, "reason: step_not_said"),
            w => panic!("reason: refusal_kept {w:?}"),
        }
        assert!(!open());
        let last = db.last_step("i1").expect("read").map(|s| s.id);
        assert_eq!(
            last.as_deref(),
            Some("s2"),
            "reason: answer_without_its_step"
        );
    }

    fn usage(id: &str, milli: Option<i64>) -> UsageRow {
        UsageRow {
            id: id.into(),
            project: "p1".into(),
            item: Some("i1".into()),
            brand: "claude".into(),
            milli,
            at: "t".into(),
        }
    }

    // DFF-S3 (6.2.3) the 80 % reminder is written once a limit, in the usage row's own
    // transaction; a brand with no conversion is not counted; a limit changed counts again
    #[test]
    fn the_80_reminder_is_once_a_limit() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let budget = |rev: i64, b: Option<i64>, k: &str| {
            db.set_budget("p1".into(), rev, b, key(k, k), keep, |_| "x".into())
                .expect("write")
        };
        let rev = db.project("p1").expect("read").expect("p").rev;
        assert!(matches!(budget(rev, Some(100), "kl"), Wrote::New(_)));
        let a = db
            .add_usage(usage("u1", Some(70)), "w1".into())
            .expect("add");
        assert!(a.warned.is_none() && a.total == 70);
        let b = db.add_usage(usage("u2", None), "w2".into()).expect("add");
        assert!(
            b.warned.is_none() && b.total == 70,
            "reason: unconverted_counted"
        );
        let c = db
            .add_usage(usage("u3", Some(10)), "w3".into())
            .expect("add");
        assert_eq!(c.warned.map(|w| w.kind), Some(WAIT_USAGE_80.to_owned()));
        let e = db
            .add_usage(usage("u4", Some(5)), "w4".into())
            .expect("add");
        assert!(e.warned.is_none(), "reason: reminded_twice");
        assert!(usage_at_limit(100, Some(100)) && !usage_at_limit(99, Some(100)));
        assert!(!usage_at_limit(500, None) && !usage_at_limit(5, Some(0)));
        let rev = db.project("p1").expect("read").expect("p").rev;
        assert_eq!(
            budget(rev - 1, Some(200), "km"),
            Wrote::Refused(FlowRefused::Stale(rev))
        );
        assert!(matches!(budget(rev, Some(100_000), "kn"), Wrote::New(_)));
        let f = db
            .add_usage(usage("u5", Some(1)), "w5".into())
            .expect("add");
        assert!(f.warned.is_none() && f.total == 86);
    }

    // USE1 what a project's AIs took in their turns is its usage, written and newly read of every
    // task of it and of no other project; with no number told it is not known, never 0; and the
    // 80 % reminder comes of the turns too, once a limit
    #[test]
    fn a_projects_usage_is_what_its_turns_took() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let known = |any, all| UsageKnown { any, all };
        let now = || {
            let k = db.usage_known("p1").expect("known");
            (db.usage_total("p1").expect("total"), k)
        };
        assert_eq!(now(), (0, known(false, true)), "reason: known_of_nothing");
        at_work(&db, "w1", "i1", TEN);
        assert_eq!(now(), (0, known(false, false)), "reason: a_zero_for_none");
        let none = rounds::RoundRow {
            tokens: None,
            ..a_round("r0", 0)
        };
        db.round_ended(none).expect("round");
        assert_eq!(now(), (0, known(false, false)), "reason: a_zero_for_none");
        db.round_ended(a_round("r1", 78)).expect("round");
        // written 78 and newly read 2; what is read again from the cache is not counted
        assert_eq!(
            now(),
            (80, known(true, false)),
            "reason: not_what_was_taken"
        );
        assert_eq!(db.usage_total("p2").expect("other"), 0);
        let remind = |id: &str| {
            let w = db.remind_80("p1", id.to_owned(), ELEVEN).expect("remind");
            w.map(|w| (w.id, w.kind))
        };
        assert_eq!(remind("w80"), None, "reason: reminded_with_no_limit");
        let budget = |b: i64, k: &str| {
            let rev = db.project("p1").expect("read").expect("p").rev;
            let set = db.set_budget("p1".into(), rev, Some(b), key(k, k), keep, |_| "x".into());
            assert!(matches!(set, Ok(Wrote::New(_))));
        };
        budget(101, "kl");
        assert_eq!(remind("w81"), None, "reason: reminded_too_early");
        budget(100, "km");
        let said = Some(("w82".to_owned(), WAIT_USAGE_80.to_owned()));
        assert_eq!(remind("w82"), said, "reason: not_reminded");
        assert_eq!(remind("w83"), None, "reason: reminded_twice");
    }

    fn a_rollback(id: &str, project: &str) -> NewRollback {
        NewRollback {
            id: id.into(),
            project: project.into(),
            item: "i1".into(),
            undo_of: None,
            b: "b".repeat(40),
            h: "c".repeat(40),
            c: "d".repeat(40),
            list_sha256: "e".repeat(64),
            who: "page:1".into(),
            at: "t".into(),
            nth: None,
        }
    }

    fn an_end(id: &str, rollback: &str) -> RollbackEndRow {
        RollbackEndRow {
            id: id.into(),
            rollback: rollback.into(),
            result: ROLLBACK_DONE.into(),
            snapshot: None,
            made: None,
            reason: None,
            at: "t".into(),
        }
    }

    // DFF-S4 (6.2.2 §2.1) a rollback locks its project until it ends; numbers go 1, 2 for the
    // item; an end is written once; the start's list sees the one not ended
    #[test]
    fn a_rollback_locks_its_project_until_its_end() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let r1 = db.begin_rollback(a_rollback("r1", "p1")).expect("write");
        assert_eq!(r1.as_ref().map(|r| r.n), Ok(1));
        assert!(db.rollback_running("p1").expect("read").is_some());
        let r2 = db.begin_rollback(a_rollback("r2", "p1")).expect("write");
        assert_eq!(r2, Err(FlowRefused::RollbackRunning), "reason: two_at_once");
        assert_eq!(db.rollbacks_unended().expect("read").len(), 1);
        assert!(db.end_rollback(an_end("e1", "r1")).expect("end"));
        assert!(
            !db.end_rollback(an_end("e1b", "r1")).expect("end"),
            "reason: two_ends"
        );
        assert!(db.rollback_running("p1").expect("read").is_none());
        // afb95 int6 N3: the one the window showed as the first is not the second
        let stale = NewRollback {
            nth: Some(1),
            ..a_rollback("r3", "p1")
        };
        let r3 = db.begin_rollback(stale).expect("write");
        assert_eq!(
            r3,
            Err(FlowRefused::StepMoved),
            "reason: another_than_shown"
        );
        let shown = NewRollback {
            nth: Some(2),
            ..a_rollback("r3", "p1")
        };
        let r3 = db.begin_rollback(shown).expect("write");
        assert_eq!(r3.map(|r| r.n), Ok(2));
        let all = db.rollbacks_of("p1").expect("read");
        assert_eq!(all.len(), 2);
        assert!(all[0].1.is_some() && all[1].1.is_none());
    }

    // DFF-S5 (6.2.1) a task in the fast lane is the item, its mark and its 快速通道 in one write
    #[test]
    fn a_small_task_is_made_with_its_mark_and_the_fast_lane() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let a = AssignRow {
            id: "as1".into(),
            project: "p1".into(),
            target: "s1".into(),
            rulebook: Some(RULEBOOK_FAST.into()),
            by: "page:1".into(),
            at: "t".into(),
        };
        let got = db
            .add_small_item(new_item("s1", None), a, key("ks", "hs"), keep, |_| {
                "x".into()
            })
            .expect("write");
        assert!(matches!(got, Wrote::New(_)));
        assert!(db.is_small("s1").expect("read"));
        assert!(
            !db.is_small("i1").expect("read"),
            "reason: every_item_small"
        );
        let assigned = db.assign_row("as1").expect("read").expect("row");
        assert_eq!(assigned.rulebook.as_deref(), Some(RULEBOOK_FAST));
    }

    // DFF-S6 (6.2.1 / 6.2.3, R10) the wait that holds a move is written in its ticket's
    // transaction: a ticket refused after it (its step moved meanwhile) leaves no wait behind; a
    // ticket filed has its wait, and the same words with another ticket are not a second row
    #[test]
    fn a_wait_is_written_with_its_ticket_or_not_at_all() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        let t = |id: &str| NewTicket {
            id: id.into(),
            item: "i1".into(),
            kind: TicketKind::Claim,
            body: "{}".into(),
            at: "t".into(),
        };
        let moved = |id: &str, ticket: &str| StepWrite {
            after: None,
            step: step_row(id, "claim", "code", Some(ticket)),
            close: Vec::new(),
            open: Vec::new(),
            lang: None,
            own: None,
            backfill: None,
            gate: None,
            tested: None,
            over: Vec::new(),
        };
        let file = |id: &str, extra: TicketExtra| {
            db.file_ticket_with(t(id), Filer::Person, extra, key(id, id), keep, |r| {
                r.id.clone()
            })
            .expect("file")
        };
        let first = TicketExtra {
            step: Some(moved("s1", "c1")),
            ..TicketExtra::default()
        };
        assert!(matches!(file("c1", first), Wrote::New(_)));
        // the same plan again with a wait: its step moved, so neither the ticket nor the wait
        let stale = TicketExtra {
            step: Some(moved("s2", "c2")),
            wait: Some(a_wait("w1", "small:i1", "a")),
            ..TicketExtra::default()
        };
        assert_eq!(file("c2", stale), Wrote::Refused(FlowRefused::StepMoved));
        assert!(
            db.ticket("c2").expect("read").is_none(),
            "reason: ticket_kept"
        );
        assert!(
            db.waits_of("p1").expect("waits").is_empty(),
            "reason: a_wait_without_its_ticket"
        );
        let held = |id: &str| TicketExtra {
            wait: Some(a_wait(id, "small:i1", "a")),
            ..TicketExtra::default()
        };
        assert!(matches!(file("c3", held("w2")), Wrote::New(_)));
        assert!(matches!(file("c4", held("w3")), Wrote::New(_)));
        let ids: Vec<String> = db
            .waits_of("p1")
            .expect("waits")
            .into_iter()
            .map(|v| v.wait.id)
            .collect();
        assert_eq!(ids, ["w2"], "reason: the_same_question_twice");
    }

    // ---- FLOW 乙段 6.3: after-merge cleanup (version V_CLEAN_DUE) ----

    /// What a file below [`V_CLEAN_DUE`] does not have (FLOW 6.3); every older-file test takes it
    /// away with the older versions' tables.
    const DROP_CLEAN_DUE: &str = "
        DROP TRIGGER worktree_lists_no_update; DROP TRIGGER worktree_lists_no_delete;
        DROP TRIGGER worktree_lists_no_reuse; DROP TABLE worktree_lists;
        DROP TRIGGER afterclean_marks_no_update; DROP TRIGGER afterclean_marks_no_delete;
        DROP TRIGGER afterclean_marks_no_reuse; DROP TABLE afterclean_marks;
        DROP TRIGGER file_trash_no_update; DROP TRIGGER file_trash_no_delete;
        DROP TRIGGER file_trash_no_reuse; DROP TABLE file_trash;
        DROP TRIGGER branch_trash_no_update; DROP TRIGGER branch_trash_no_delete;
        DROP TRIGGER branch_trash_no_reuse; DROP TABLE branch_trash;
        DROP TRIGGER trash_ends_no_update; DROP TRIGGER trash_ends_no_delete;
        DROP TRIGGER trash_ends_no_reuse; DROP TABLE trash_ends;";

    const CLEAN_DUE_TABLES: [&str; 5] = [
        "worktree_lists",
        "afterclean_marks",
        "file_trash",
        "branch_trash",
        "trash_ends",
    ];

    // DAC-S1 (6.3 §4) a version 14 file (5.2's) opens at FLOW_SCHEMA with V_CLEAN_DUE's five
    // tables and their triggers, its rows kept (6.2's V_FOUR runs first, V_GRAPH and V_COUNCIL
    // after)
    #[test]
    fn a_version_14_file_comes_to_the_clean_due_version_with_every_table() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_FOUR).expect("no 6.2 tables");
        c.execute_batch(DROP_CLEAN_DUE).expect("no 6.3 tables");
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_SUMMARY)
            .expect("back to 14");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        const { assert!(V_CLEAN_DUE < FLOW_SCHEMA) };
        assert_eq!(table_cols(&c, "worktree_lists"), WT_LIST_COLS);
        assert_eq!(table_cols(&c, "afterclean_marks"), AC_MARK_COLS);
        assert_eq!(table_cols(&c, "file_trash"), FILE_TRASH_COLS);
        assert_eq!(table_cols(&c, "branch_trash"), BRANCH_TRASH_COLS);
        assert_eq!(table_cols(&c, "trash_ends"), TRASH_END_COLS);
        for t in CLEAN_DUE_TABLES {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(
                reuse.contains("append_only"),
                "reason: no_reuse_trigger {t}"
            );
        }
        assert_eq!(db.projects().expect("list").len(), 1, "reason: rows_lost");
        assert!(db.after_marks().expect("marks").is_empty());
    }

    fn ac_mark(id: &str, kind: &str, r: &str) -> AfterMarkRow {
        AfterMarkRow {
            id: id.into(),
            item: "i1".into(),
            kind: kind.into(),
            r#ref: r.into(),
            at_ms: 1,
            at: "t".into(),
        }
    }

    fn ac_log(id: &str, list: &str) -> CleanupRow {
        CleanupRow {
            id: id.into(),
            list: list.into(),
            seat: "seat_a".into(),
            name: "a.log".into(),
            bytes: 3,
            result: "trashed".into(),
            at: "t".into(),
        }
    }

    fn file_row(id: &str, name: &str) -> FileTrashRow {
        FileTrashRow {
            id: id.into(),
            item: "i1".into(),
            list: "dfa_1".into(),
            seat: "seat_a".into(),
            trash_name: name.into(),
            orig_path: "out/a.log".into(),
            size: 3,
            sha256: String::new(),
            at_ms: 1,
            at: "t".into(),
        }
    }

    fn branch_row(id: &str) -> BranchTrashRow {
        BranchTrashRow {
            id: id.into(),
            item: "i1".into(),
            list: "dfa_1".into(),
            seat: "seat_a".into(),
            branch: "seat/a1-1212".into(),
            sha: "a".repeat(40),
            at_ms: 1,
            at: "t".into(),
        }
    }

    fn ac_end(id: &str, row: &str, result: &str) -> TrashEndRow {
        TrashEndRow {
            id: id.into(),
            row: row.into(),
            result: result.into(),
            why: None,
            at: "t".into(),
        }
    }

    // DAC-S2 (6.3 §2, §3; afb95 N2 of 3.4) a list is confirmed once; a trash row ends once (a
    // restore and the seven days meeting: the first stands); the five tables are only added to
    #[test]
    fn a_list_is_confirmed_once_and_a_trash_row_ends_once() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        let w = AfterConfirm {
            files: vec![file_row("ft1", "100-flow-i1-1")],
            branches: vec![branch_row("bt1")],
            cleanups: vec![ac_log("cx1", "dfa_1")],
            mark: ac_mark("m1", MARK_CONFIRMED, "dfa_1"),
        };
        assert!(db.after_confirm("dfa_1", w.clone()).expect("first"));
        let mut again = w;
        again.files[0].id = "ft2".into();
        again.files[0].trash_name = "100-flow-i1-2".into();
        again.branches[0].id = "bt2".into();
        again.cleanups[0].id = "cx2".into();
        again.mark.id = "m2".into();
        assert!(
            !db.after_confirm("dfa_1", again).expect("second"),
            "reason: confirmed_twice"
        );
        let (files, branches) = db.trash_waiting().expect("waiting");
        assert_eq!((files.len(), branches.len()), (1, 1));
        let first = db.end_trash(ac_end("e1", "ft1", "restored"), ac_log("cx3", "dfa_1"));
        assert!(first.expect("end"), "reason: not_ended");
        let twice = db.end_trash(ac_end("e2", "ft1", "purged"), ac_log("cx4", "dfa_1"));
        assert!(!twice.expect("end again"), "reason: ended_twice");
        let (files, branches) = db.trash_waiting().expect("waiting");
        assert_eq!((files.len(), branches.len()), (0, 1));
        assert_eq!(db.trash_ends().expect("ends").len(), 1);
        let c = raw(&p);
        for t in CLEAN_DUE_TABLES {
            assert!(keeps_rows(&c, t), "{t}");
        }
        assert!(refused(c.execute("UPDATE branch_trash SET sha = 'x'", [])));
        assert!(refused(
            c.execute("UPDATE file_trash SET orig_path = '/etc/x'", [])
        ));
    }

    // DAC-S4 (2.4.5 B, 18992 碼 L3) a mark kept once since the hand-in: pressed twice, one row; a
    // later hand-in takes its own
    #[test]
    fn a_mark_kept_once_is_one_row_until_the_next_hand_in() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        let mark = |id: &str| ac_mark(id, MARK_MERGED, &"b".repeat(40));
        let at = mark("m1").at;
        assert!(db.add_after_mark_once(mark("m1"), &at).expect("first"));
        let again = db.add_after_mark_once(mark("m2"), &at).expect("again");
        assert!(!again, "reason: two_rows");
        assert_eq!(db.after_marks().expect("marks").len(), 1);
        let later = format!("{at}z");
        assert!(db.add_after_mark_once(mark("m3"), &later).expect("later"));
    }

    // DAC-S3 (6.3 §2) accepted_at is the latest 對 while the item stands accepted; none before
    #[test]
    fn accepted_at_is_none_until_the_person_says_ok() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.add_after_mark(ac_mark("m1", MARK_MERGED, &"b".repeat(40)))
            .expect("mark");
        assert_eq!(db.after_marks().expect("marks").len(), 1);
        assert_eq!(db.accepted_at("nobody").expect("read"), None);
        with_item(&db);
        done_on_i1(&db, "d1");
        assert_eq!(
            db.accepted_at("i1").expect("read"),
            None,
            "reason: done_is_accepted"
        );
        let t = NewTicket {
            id: "v1".into(),
            item: "i1".into(),
            kind: TicketKind::Verdict,
            body: format!(r#"{{"verdict":"{VERDICT_PASS}","done_ticket":"d1"}}"#),
            at: "t2".into(),
        };
        let w = db
            .verdict(t, "d1".into(), key("v1", "v1"), keep, |r| r.id.clone())
            .expect("verdict");
        assert!(matches!(w, Wrote::New(_)), "{w:?}");
        assert_eq!(db.accepted_at("i1").expect("read").as_deref(), Some("t2"));
        // handed in again after the 對: not accepted, not due
        done_on_i1(&db, "d2");
        assert_eq!(
            db.accepted_at("i1").expect("read"),
            None,
            "reason: old_ok_counts"
        );
    }

    // ---- FLOW 2.3: graph layouts (version V_GRAPH) ----

    /// What a file below [`V_GRAPH`] does not have (FLOW 2.3): `graph_layouts` and its three
    /// triggers, nothing of another feature's; every older-file test takes it away.
    const DROP_GRAPH: &str = "
        DROP TRIGGER graph_layouts_no_update; DROP TRIGGER graph_layouts_no_delete;
        DROP TRIGGER graph_layouts_no_reuse; DROP TABLE graph_layouts;";

    // DGR-S1 (2.3 §1) a version 16 file (6.3's) goes through V_GRAPH and opens with
    // graph_layouts and its triggers, its rows kept
    #[test]
    fn a_version_16_file_comes_to_the_graph_version_with_its_table() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_CLEAN_DUE)
            .expect("back to 16");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        assert_eq!(table_cols(&c, "graph_layouts"), GRAPH_LAYOUT_COLS);
        for t in ["no_update", "no_delete", "no_reuse"] {
            let sql = trigger_sql(&c, &format!("graph_layouts_{t}"));
            assert!(
                sql.contains("append_only"),
                "reason: no_trigger graph_layouts_{t}"
            );
        }
        assert_eq!(db.projects().expect("list").len(), 1, "reason: rows_lost");
        let none = db.layouts_of(&rulebook_graph_ref(RULEBOOK_GENERAL));
        assert!(none.expect("layouts").is_empty());
    }

    fn graph_cell(key: &str, kind: &str) -> Cell {
        Cell {
            key: key.into(),
            kind: kind.into(),
            todo: Vec::new(),
            rules: Vec::new(),
            settings: Vec::new(),
            exits: Exits::default(),
        }
    }

    // DGR-S2 (2.3 §1, §3) settings and exits are kept and read back as they were; a cell with
    // none keeps the text it had before 2.3; a key or a kind of exit not known does not read
    #[test]
    fn a_cells_settings_and_exits_round_trip_and_old_text_is_the_same() {
        let old = builtin_json(BUILTIN_GENERAL);
        assert!(
            !old.contains("exits") && !old.contains("settings"),
            "reason: old_text_changed"
        );
        let mut ask = graph_cell("ask_1", "ask");
        ask.settings = vec![("question".into(), Setting::Text("go on?".into()))];
        ask.exits.fail = Some(Fail::Retry(2));
        let mut split = graph_cell("split", "branch");
        split.exits = Exits {
            ok: Some("ask_1".into()),
            results: vec![
                Branch {
                    when: When::CountAtLeast(5),
                    to: "ask_1".into(),
                    label: Label::Text("many".into()),
                },
                Branch {
                    when: When::VerdictIs(Verdict::Fail),
                    to: "ask_1".into(),
                    label: Label::Key("ui.graph.when.verdict_fail".into()),
                },
            ],
            fail: Some(Fail::Stop),
        };
        let cells = vec![ask, split];
        let text = cells_json(&cells);
        assert_eq!(cells_of_json(&text), Some(cells), "reason: not_read_back");
        let wrong = [
            r#"[{"key":"a","kind":"ask","todo":[],"rules":[],"exits":{"maybe":"b"}}]"#,
            r#"[{"key":"a","kind":"ask","todo":[],"rules":[],"exits":{"fail":{"later":1}}}]"#,
            r#"[{"key":"a","kind":"ask","todo":[],"rules":[],"exits":{"fail":{"retry":300}}}]"#,
            r#"[{"key":"a","kind":"ask","todo":[],"rules":[],"settings":{"q":[1]}}]"#,
            concat!(
                r#"[{"key":"a","kind":"ask","todo":[],"rules":[],"#,
                r#""exits":{"results":[{"when":"x","to":"b"}]}}]"#
            ),
        ];
        for w in wrong {
            assert_eq!(cells_of_json(w), None, "reason: read_a_guess {w}");
        }
    }

    fn layout_at(version: i64, x: i64) -> NewLayout {
        NewLayout {
            graph_ref: rulebook_graph_ref(RULEBOOK_GENERAL),
            version,
            mode: LAYOUT_FREE.into(),
            positions: vec![("claim".into(), x, 8)],
            by: "page:1".into(),
        }
    }

    // DGR-S3 (2.3 §1, 18992 r1 L2) a layout saved on version 1 is the one in force for version 3
    // when 2 and 3 have none; a layout for version 2 once 3 is out is 409 layout_version_stale;
    // rows are only added
    #[test]
    fn a_layout_is_carried_to_later_versions_and_saved_only_for_the_latest() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        let g = rulebook_graph_ref(RULEBOOK_GENERAL);
        let w = db.put_layout(layout_at(1, 40), key("l1", "l1"), keep, |r| r.id.clone());
        let first = match w.expect("put") {
            Wrote::New(r) => r,
            other => panic!("reason: no_layout {other:?}"),
        };
        assert_eq!(first.id, format!("{g}@1#1"));
        let text = builtin_json(BUILTIN_GENERAL);
        new_version(edit_to(&db, "e2", 1, CellsFrom::Given(text.clone())));
        new_version(edit_to(&db, "e3", 2, CellsFrom::Given(text)));
        let now = db.layout_for(&g, 3).expect("read").map(|r| r.version);
        assert_eq!(now, Some(1), "reason: v1_not_carried");
        assert_eq!(
            positions_of(&first.positions_json),
            Some(vec![("claim".to_string(), 40, 8)])
        );
        let w = db.put_layout(layout_at(2, 48), key("l2", "l2"), keep, |r| r.id.clone());
        match w.expect("put") {
            Wrote::Refused(FlowRefused::Answer { status, body, .. }) => {
                assert_eq!(status, 409);
                assert!(body.contains("layout_version_stale"), "reason: code {body}");
                assert!(body.contains("\"latest\":3"), "reason: latest {body}");
            }
            other => panic!("reason: stale_layout_saved {other:?}"),
        }
        let w = db.put_layout(layout_at(3, 56), key("l3", "l3"), keep, |r| r.id.clone());
        assert!(
            matches!(w.expect("put"), Wrote::New(_)),
            "reason: latest_refused"
        );
        let now = db.layout_for(&g, 3).expect("read").map(|r| r.version);
        assert_eq!(now, Some(3));
        let c = raw(&d.path().join(FLOW_FILE));
        let up = c.execute("UPDATE graph_layouts SET mode = 'snap'", []);
        assert!(up.is_err(), "reason: layout_updated");
        let del = c.execute("DELETE FROM graph_layouts", []);
        assert!(del.is_err(), "reason: layout_deleted");
        assert_eq!(db.layouts_of(&g).expect("rows").len(), 2);
    }

    // ---- FLOW 乙段 2.5: 遇事不決 (version V_COUNCIL) ----

    /// What a file below [`V_COUNCIL`] does not have (FLOW 2.5): only 2.5's own tables and
    /// triggers; every older-file test takes it away after the older versions' tables.
    const DROP_COUNCIL: &str = "
        DROP TRIGGER councils_no_update; DROP TRIGGER councils_no_delete;
        DROP TRIGGER councils_no_reuse; DROP TABLE councils;
        DROP TRIGGER council_members_no_update; DROP TRIGGER council_members_no_delete;
        DROP TRIGGER council_members_no_reuse; DROP TABLE council_members;
        DROP TRIGGER council_answers_no_update; DROP TRIGGER council_answers_no_delete;
        DROP TRIGGER council_answers_no_reuse; DROP TABLE council_answers;
        DROP TRIGGER council_marks_no_update; DROP TRIGGER council_marks_no_delete;
        DROP TRIGGER council_marks_no_reuse; DROP TABLE council_marks;
        DROP TRIGGER council_conclusions_no_update; DROP TRIGGER council_conclusions_no_delete;
        DROP TRIGGER council_conclusions_no_reuse; DROP TABLE council_conclusions;
        DROP TRIGGER council_combos_no_update; DROP TRIGGER council_combos_no_delete;
        DROP TRIGGER council_combos_no_reuse; DROP TABLE council_combos;
        DROP TRIGGER council_sends_no_update; DROP TRIGGER council_sends_no_delete;
        DROP TRIGGER council_sends_no_reuse; DROP TABLE council_sends;";

    const COUNCIL_TABLES: [&str; 7] = [
        "councils",
        "council_members",
        "council_answers",
        "council_marks",
        "council_conclusions",
        "council_combos",
        "council_sends",
    ];

    // DCN-S1 (2.5 §4) a version 16 file (6.3's, so no graph_layouts either) opens at V_COUNCIL
    // with the seven tables and their triggers, its rows kept; DROP_COUNCIL names 2.5's tables
    // only
    #[test]
    fn a_version_16_file_comes_to_the_council_version_with_every_table() {
        for t in DROP_COUNCIL
            .split(';')
            .filter_map(|s| s.trim().strip_prefix("DROP TABLE "))
        {
            assert!(
                COUNCIL_TABLES.contains(&t),
                "reason: drops_another_features_table {t}"
            );
        }
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_GRAPH).expect("no 2.3 table");
        c.execute_batch(DROP_COUNCIL).expect("no 2.5 tables");
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_CLEAN_DUE)
            .expect("back to 16");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        const { assert!(V_COUNCIL < FLOW_SCHEMA) };
        assert_eq!(table_cols(&c, "councils"), COUNCIL_COLS);
        assert_eq!(table_cols(&c, "council_members"), CN_MEMBER_COLS);
        assert_eq!(table_cols(&c, "council_answers"), CN_ANSWER_COLS);
        assert_eq!(table_cols(&c, "council_marks"), CN_MARK_COLS);
        assert_eq!(table_cols(&c, "council_conclusions"), CN_CONCLUSION_COLS);
        assert_eq!(table_cols(&c, "council_combos"), CN_COMBO_COLS);
        assert_eq!(table_cols(&c, "council_sends"), CN_SEND_COLS);
        for t in COUNCIL_TABLES {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(
                reuse.contains("append_only"),
                "reason: no_reuse_trigger {t}"
            );
        }
        assert_eq!(db.projects().expect("list").len(), 1, "reason: rows_lost");
        assert!(db.councils_open().expect("open").is_empty());
    }

    // ---- FLOW 2.6: 乾跑 (version V_DRY) ----

    /// What a file below [`V_DRY`] does not have (FLOW 2.6): only 2.6's own tables and triggers;
    /// every older-file test takes it away after [`DROP_CUSTOM`].
    const DROP_DRY: &str = "
        DROP TRIGGER run_modes_no_update; DROP TRIGGER run_modes_no_delete;
        DROP TRIGGER run_modes_no_reuse; DROP TABLE run_modes;
        DROP TRIGGER dry_records_no_update; DROP TRIGGER dry_records_no_delete;
        DROP TRIGGER dry_records_no_reuse; DROP TABLE dry_records;";

    const DRY_TABLES: [&str; 2] = ["run_modes", "dry_records"];

    /// What a file below [`V_REPORT`] does not have (FLOW 2.4.4): only 2.4.4's own table and
    /// triggers; every older-file test takes it away after [`DROP_DRY`].
    const DROP_REPORT: &str = "
        DROP TRIGGER IF EXISTS cell_reports_no_update; DROP TRIGGER IF EXISTS cell_reports_no_delete;
        DROP TRIGGER IF EXISTS cell_reports_no_reuse; DROP TABLE IF EXISTS cell_reports;";

    // DFO-S1 (2.4.4 §3, test 12) a version 20 file (2.6's) opens at V_REPORT with its table and
    // triggers and its rows kept; the rows are only added
    #[test]
    fn a_version_20_file_comes_to_the_reports_version_with_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_DRY)
            .expect("back to 20");
        drop(c);
        let db = open_at(&p);
        assert!(db.item("i1").expect("item").is_some(), "reason: a_row_lost");
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        const { assert!(V_DRY < V_REPORT && V_REPORT <= FLOW_SCHEMA) };
        assert_eq!(
            table_cols(&c, "cell_reports"),
            REPORT_COLS,
            "reason: no_reports_table"
        );
        c.execute(
            "INSERT INTO cell_reports (id, step, item, cell, version, result, said, seat, at)
             VALUES ('cr1', 's1', 'i1', 'cc_a', 1, 'ok', 'done', 'seat_a', 't')",
            [],
        )
        .expect("a report");
        assert!(
            refused(c.execute("UPDATE cell_reports SET said = 'x'", [])),
            "reason: a_report_rewritten"
        );
        assert!(refused(c.execute("DELETE FROM cell_reports", [])));
    }

    /// What a file below [`V_CALLS`] does not have (FLOW 2.4.5 B): its three tables and their
    /// triggers; every older-file test takes them away after [`DROP_REPORT`].
    const DROP_CALLS: &str = "
        DROP TRIGGER IF EXISTS seat_calls_no_update; DROP TRIGGER IF EXISTS seat_calls_no_delete;
        DROP TRIGGER IF EXISTS seat_calls_no_reuse; DROP TABLE IF EXISTS seat_calls;
        DROP TRIGGER IF EXISTS seat_calls_sent_no_update;
        DROP TRIGGER IF EXISTS seat_calls_sent_no_delete;
        DROP TRIGGER IF EXISTS seat_calls_sent_no_reuse; DROP TABLE IF EXISTS seat_calls_sent;
        DROP TRIGGER IF EXISTS head_seen_no_update; DROP TRIGGER IF EXISTS head_seen_no_delete;
        DROP TRIGGER IF EXISTS head_seen_no_reuse; DROP TABLE IF EXISTS head_seen;";

    /// What a file below [`V_NOTES`] does not have (FLOW 3.3.3): its four tables and their
    /// triggers; every older-file test takes them away before [`DROP_CALLS`].
    const DROP_NOTES: &str = "
        DROP TRIGGER IF EXISTS notes_no_update; DROP TRIGGER IF EXISTS notes_no_delete;
        DROP TRIGGER IF EXISTS notes_no_reuse; DROP TABLE IF EXISTS notes;
        DROP TRIGGER IF EXISTS note_sent_no_update; DROP TRIGGER IF EXISTS note_sent_no_delete;
        DROP TRIGGER IF EXISTS note_sent_no_reuse; DROP TABLE IF EXISTS note_sent;
        DROP TRIGGER IF EXISTS note_acks_no_update; DROP TRIGGER IF EXISTS note_acks_no_delete;
        DROP TRIGGER IF EXISTS note_acks_no_reuse; DROP TABLE IF EXISTS note_acks;
        DROP TRIGGER IF EXISTS note_wakes_no_update; DROP TRIGGER IF EXISTS note_wakes_no_delete;
        DROP TRIGGER IF EXISTS note_wakes_no_reuse; DROP TABLE IF EXISTS note_wakes;";

    /// What a file below [`V_FOLDERS`] does not have (FLOW 2.4.5 B); every older-file test takes it
    /// away first.
    const DROP_FOLDERS: &str = "
        DROP TRIGGER IF EXISTS project_folders_no_update;
        DROP TRIGGER IF EXISTS project_folders_no_delete;
        DROP TRIGGER IF EXISTS project_folders_no_reuse; DROP TABLE IF EXISTS project_folders;
        DROP INDEX IF EXISTS steps_of; DROP INDEX IF EXISTS tickets_of;
        DROP TABLE IF EXISTS item_testers; DROP TABLE IF EXISTS guard_seats;
        DROP TABLE IF EXISTS tester_waits; DROP TABLE IF EXISTS tester_wait_ends;
        DROP TABLE IF EXISTS report_dones; DROP TABLE IF EXISTS cell_report_runs;
        DROP TABLE IF EXISTS cell_not_runs; DROP TABLE IF EXISTS cell_not_run_plans;
        DROP TABLE IF EXISTS receipt_rows; DROP TABLE IF EXISTS run_asides;";

    /// What a file below [`V_TESTERS`] does not have (FLOW 2.4.6, and 2.1.5 after it), alone: a
    /// version 26 file keeps its indexes. A table's triggers and indexes go with it.
    const DROP_TESTERS: &str = "
        DROP TABLE item_testers; DROP TABLE guard_seats; DROP TABLE tester_waits;
        DROP TABLE tester_wait_ends; DROP TABLE report_dones; DROP TABLE cell_report_runs;
        DROP TABLE cell_not_runs; DROP TABLE cell_not_run_plans; DROP TABLE receipt_rows;
        DROP TABLE run_asides;";

    /// What a file below [`V_ITEM_INDEXES`] does not have (FLOW 3.3.10), alone: a version 25 file
    /// keeps its `project_folders`.
    const DROP_ITEM_INDEXES: &str = "DROP INDEX steps_of; DROP INDEX tickets_of;";

    /// A version 25 file at `p`: item i1 with a step and a ticket, and project p1's folder.
    fn without_indexes(p: &Path) {
        let db = open_at(p);
        with_item(&db);
        let folder = in_folder("f1", "/a");
        let now = db.folder_moment("p1").expect("read");
        assert!(db.folder_put(folder, None, &now).expect("put"));
        drop(db);
        let c = raw(p);
        c.execute_batch(
            "INSERT INTO tickets (id, project, item, kind, who, body, at)
             VALUES ('t1', 'p1', 'i1', 'claim', 'seat:a', '{}', 'at');
             INSERT INTO steps (id, item, from_cell, to_cell, ruleset, ruleset_version, prompt, at)
             VALUES ('s1', 'i1', 'claim', 'code', 'builtin:fast', 1, '', 'at');",
        )
        .expect("a step and a ticket");
        c.execute_batch(DROP_TESTERS).expect("no 2.4.6 tables");
        c.execute_batch(DROP_ITEM_INDEXES).expect("no indexes");
        c.pragma_update(None, "user_version", V_FOLDERS)
            .expect("back to 25");
    }

    /// The file's version and which of the two indexes are in it.
    fn indexes_at(p: &Path) -> (i64, Vec<String>) {
        let c = raw(p);
        let v = c.query_row("PRAGMA user_version", [], |r| r.get(0));
        let sql = "SELECT name FROM sqlite_master WHERE type = 'index'
                   AND name IN ('steps_of', 'tickets_of') ORDER BY name";
        let mut st = c.prepare(sql).expect("indexes");
        let names = st.query_map([], |r| r.get(0)).expect("rows");
        let names = names.collect::<rusqlite::Result<_>>().expect("names");
        (v.expect("version"), names)
    }

    /// The step, the ticket and the folder of [`without_indexes`] are all there, each once.
    fn all_kept(p: &Path) -> bool {
        let c = raw(p);
        ["steps", "tickets", "project_folders"].iter().all(|t| {
            let n = c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0));
            n == Ok(1_i64)
        })
    }

    // SIX1 (3.3.10) a version 25 file opens at the last version with both indexes, every row kept; opened again
    // it is the same
    #[test]
    fn a_version_25_file_gets_the_indexes_and_keeps_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        without_indexes(&p);
        assert_eq!(indexes_at(&p), (V_FOLDERS, Vec::new()), "precondition");
        let both = vec!["steps_of".to_owned(), "tickets_of".to_owned()];
        for _ in 0..2 {
            let db = open_at(&p);
            let step = db.last_step("i1").expect("read").map(|s| s.id);
            assert_eq!(step.as_deref(), Some("s1"), "reason: step_lost");
            assert_eq!(db.tickets_of("i1").expect("read").len(), 1);
            drop(db);
            let now = indexes_at(&p);
            assert_eq!(now, (FLOW_SCHEMA, both.clone()), "reason: no_index");
            assert!(all_kept(&p), "reason: rows_lost");
        }
    }

    // SIX2 (3.3.10) an item's steps and tickets are found by the indexes, never by reading the
    // table through, in the very words the reads use
    #[test]
    fn an_items_steps_and_tickets_are_found_by_the_indexes() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        drop(open_at(&p));
        let c = raw(&p);
        let plan = |sql: &str| -> Vec<String> {
            let mut st = c
                .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                .expect("plan");
            let given = vec!["x"; st.parameter_count()];
            let given = rusqlite::params_from_iter(given);
            let lines = st.query_map(given, |r| r.get(3)).expect("lines");
            lines.collect::<rusqlite::Result<_>>().expect("text")
        };
        let asked = [
            ("steps_of", steps_sql()),
            ("steps_of", last_steps_sql(1)),
            ("steps_of", last_steps_sql(2)),
            ("tickets_of", tickets_sql()),
            ("tickets_of", last_ticket_sql()),
            ("tickets_of", REVIEWED_SQL.to_owned()),
            ("tickets_of", DONE_SQL.to_owned()),
            ("tickets_of", custom::ACCEPTED_SQL.to_owned()),
        ];
        for (index, sql) in asked {
            let lines = plan(&sql);
            let by = lines.iter().any(|l| l.contains(index));
            assert!(by, "reason: not_by_the_index {sql} {lines:?}");
            let through = lines.iter().any(|l| l.starts_with("SCAN"));
            assert!(!through, "reason: read_through {sql} {lines:?}");
        }
    }

    // SIX3 (3.3.10, afb95 r2 L1) the second index cannot be made: the file is refused and is as it
    // was, the first index not in it; with what was in the way gone it opens
    #[test]
    fn an_index_that_fails_leaves_the_file_as_it_was() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        without_indexes(&p);
        raw(&p)
            .execute_batch("CREATE TABLE tickets_of (x TEXT)")
            .expect("in the way");
        let _ = refused_with(&p);
        assert_eq!(indexes_at(&p), (V_FOLDERS, Vec::new()), "reason: half_done");
        assert!(all_kept(&p), "reason: rows_lost");
        raw(&p)
            .execute_batch("DROP TABLE tickets_of")
            .expect("out of the way");
        drop(open_at(&p));
        let (v, names) = indexes_at(&p);
        assert_eq!((v, names.len()), (FLOW_SCHEMA, 2));
        assert!(all_kept(&p), "reason: rows_lost");
    }

    /// Project p1's folder said to be `folder`, by the row `id`.
    fn in_folder(id: &str, folder: &str) -> folders::FolderRow {
        folders::FolderRow {
            id: id.into(),
            project: "p1".into(),
            folder: folder.into(),
            owner: "seat_a".into(),
            by: "page:1".into(),
            at: TEN.into(),
            left: "[]".into(),
        }
    }

    // FLD1 (2.4.5 B) a version 24 file opens at V_FOLDERS with the table and its triggers, its
    // rows kept; a project's last folder counts, and one said after another read is not written
    #[test]
    fn a_projects_last_folder_counts() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        at_work(&db, "w1", "i1", TEN);
        db.round_ended(a_round("r1", 7)).expect("round");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.pragma_update(None, "user_version", V_ROUNDS)
            .expect("back to 24");
        drop(c);
        let db = open_at(&p);
        assert_eq!(outputs_on(&db, "i1").len(), 1, "reason: rows_lost");
        assert_eq!(table_cols(&raw(&p), "project_folders"), FOLDER_COLS);
        assert_eq!(db.project_folder("p1").expect("read"), None);
        let put = |id: &str, folder: &str, was: Option<&str>| {
            let now = db.folder_moment("p1").expect("read");
            db.folder_put(in_folder(id, folder), was.map(str::to_owned), &now)
                .expect("put")
        };
        assert!(put("f1", "/a", None));
        assert!(!put("f2", "/b", None), "reason: over_one_not_read");
        assert!(put("f2", "/b", Some("f1")));
        assert!(!put("f3", "/c", Some("f1")), "reason: over_a_later_one");
        let now = db.project_folder("p1").expect("read");
        assert_eq!(now, Some(in_folder("f2", "/b")), "reason: not_the_last");
        assert!(db.folders_left().expect("read").is_empty());
        let all = db.folders_of("p1").expect("read");
        let want = [in_folder("f1", "/a"), in_folder("f2", "/b")];
        assert_eq!(all, want, "reason: not_in_order");
        assert_eq!(db.project_folder("p2").expect("read"), None);
        // r12d §3: a ticket written since the tasks were read, nothing is written over it
        let then = db.folder_moment("p1").expect("read");
        let aside = "INSERT INTO defers (id, project, item, action, position, who, at)
                     VALUES ('d1', 'p1', 'i1', 'defer', 1, 'human:p1', ?1)";
        raw(&p).execute(aside, params![ELEVEN]).expect("put aside");
        let late = db.folder_put(in_folder("f3", "/c"), Some("f2".to_owned()), &then);
        assert!(!late.expect("put"), "reason: over_work_not_read");
        assert!(put("f3", "/c", Some("f2")), "reason: nothing_since");
        let c = raw(&p);
        assert!(refused(c.execute("DELETE FROM project_folders", [])));
    }

    /// What a file below [`V_ROUNDS`] does not have (FLOW 3.3.4): its two tables and their
    /// triggers; every older-file test takes them away before [`DROP_NOTES`].
    const DROP_ROUNDS: &str = "
        DROP TRIGGER IF EXISTS rounds_no_update; DROP TRIGGER IF EXISTS rounds_no_delete;
        DROP TRIGGER IF EXISTS rounds_no_reuse; DROP TABLE IF EXISTS rounds;
        DROP TRIGGER IF EXISTS round_shares_no_update;
        DROP TRIGGER IF EXISTS round_shares_no_delete;
        DROP TRIGGER IF EXISTS round_shares_no_reuse; DROP TABLE IF EXISTS round_shares;";

    const TEN: &str = "2026-12-12T10:00:00.000Z";
    const PAST_TEN: &str = "2026-12-12T10:05:00.000Z";
    const ELEVEN: &str = "2026-12-12T11:00:00.000Z";

    /// A round of seat_a from [`TEN`] to [`ELEVEN`].
    fn a_round(id: &str, output: i64) -> rounds::RoundRow {
        rounds::RoundRow {
            id: id.into(),
            seat: "seat_a".into(),
            brand: "claude".into(),
            start_at: TEN.into(),
            end_at: ELEVEN.into(),
            why: rounds::ROUND_DONE.into(),
            tokens: Some(rounds::Tokens {
                output,
                fresh: 2,
                reread: 3,
            }),
            helpers: true,
        }
    }

    /// seat_a at work on `item` from `at`.
    fn at_work(db: &FlowDb, id: &str, item: &str, at: &str) {
        let span = NewSpan {
            run: format!("task:{item}"),
            ..running(id, "seat:seat_a", at)
        };
        db.open_span(span).expect("span");
    }

    fn outputs_on(db: &FlowDb, item: &str) -> Vec<(String, Option<i64>, bool)> {
        let all = db.rounds_on(&[item]).expect("rounds");
        all.into_iter()
            .map(|r| (r.round.id, r.tokens.map(|t| t.output), r.split))
            .collect()
    }

    // RND3 (3.3.4) a version 23 file (3.3.3's) opens at V_ROUNDS with the two tables and their
    // triggers and its rows kept; the rows are only added
    #[test]
    fn a_version_23_file_comes_to_the_rounds_version_with_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        role(&db, "r1", Role::Write, "seat_a", true);
        noted(&db, "n1", "kept");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.pragma_update(None, "user_version", V_NOTES)
            .expect("back to 23");
        drop(c);
        let db = open_at(&p);
        assert_eq!(taken(&db, "seat_a", None), [one("n1", false)]);
        let c = raw(&p);
        const { assert!(V_NOTES < V_ROUNDS && V_ROUNDS <= FLOW_SCHEMA) };
        assert_eq!(table_cols(&c, "rounds"), ROUND_COLS);
        assert_eq!(table_cols(&c, "round_shares"), ROUND_SHARE_COLS);
        at_work(&db, "w1", "i1", TEN);
        db.round_ended(a_round("r1", 7)).expect("round");
        assert!(
            refused(c.execute("UPDATE rounds SET output = 0", [])),
            "reason: a_number_rewritten"
        );
        assert!(refused(c.execute("DELETE FROM round_shares", [])));
    }

    // RND4 (做法 r3 M1) a round goes to what its seat worked between its two times, not to what
    // is open when it is written; one closed at its very start was before it
    #[test]
    fn a_round_goes_to_what_was_worked_between_its_times() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        for i in ["i0", "i2"] {
            added(add(&db, new_item(i, None)));
        }
        at_work(&db, "w0", "i0", "2026-12-12T09:00:00.000Z");
        db.close("w0".into(), ended(TEN, 1)).expect("close");
        at_work(&db, "w1", "i1", TEN);
        db.close("w1".into(), ended(ELEVEN, 1)).expect("close");
        // the next task began after the round ended and before it is written
        at_work(&db, "w2", "i2", ELEVEN);
        let projects = db.round_ended(a_round("r1", 100)).expect("round");
        assert_eq!(projects, BTreeSet::from(["p1".to_owned()]));
        assert_eq!(outputs_on(&db, "i1"), [("r1".to_owned(), Some(100), false)]);
        assert!(
            outputs_on(&db, "i2").is_empty(),
            "reason: to_the_task_after"
        );
        assert!(
            outputs_on(&db, "i0").is_empty(),
            "reason: to_the_one_before"
        );
        // the same one again is not kept twice
        let again = db.round_ended(a_round("r1", 100)).expect("again");
        assert!(again.is_empty());
        assert_eq!(outputs_on(&db, "i1").len(), 1, "reason: twice");
    }

    // RND6 (做法 r5) a reviewer has no span of its own: its round goes to what it filed a review
    // of in it, else to what it was called to review when the round began; one that writes
    // another task and filed none of it leaves it all to its own
    #[test]
    fn a_reviewers_round_goes_to_what_it_reviewed() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        for i in ["i2", "i3"] {
            added(add(&db, new_item(i, None)));
        }
        let on = |id: &str, item: &str, at: &str| {
            let wants = vec![want(id, "review", item)];
            db.calls_turn("seat_a", at, |_| Ok(Some(wants)))
                .expect("turn")
                .expect("judged");
        };
        let of = |item: &str| {
            let all = db.rounds_on(&[item]).expect("rounds");
            let one = |r: rounds::RoundOn| (r.round.id, r.role, r.tokens.map(|t| t.output));
            all.into_iter().map(one).collect::<Vec<_>>()
        };
        let review = |r: &str, n| (r.to_owned(), Role::Review, Some(n));
        let write = |r: &str, n| (r.to_owned(), Role::Write, Some(n));
        // called half-way through a round that was of something else: not of it
        on("c1", "i1", PAST_TEN);
        assert!(
            db.round_ended(a_round("r1", 9)).expect("r1").is_empty(),
            "reason: called_after_it_began"
        );
        // called before it began, no review yet
        let later = |id: &str, n: i64| rounds::RoundRow {
            start_at: ELEVEN.into(),
            end_at: "2026-12-12T12:00:00.000Z".into(),
            ..a_round(id, n)
        };
        db.round_ended(later("r2", 10)).expect("r2");
        assert_eq!(of("i1"), [review("r2", 10)], "reason: called_not_counted");
        // it writes i2 and filed nothing of i1: all i2's
        at_work(&db, "w2", "i2", "2026-12-12T11:30:00.000Z");
        db.round_ended(later("r3", 20)).expect("r3");
        assert_eq!(of("i1").len(), 1, "reason: half_to_one_not_begun");
        assert_eq!(of("i2"), [write("r3", 20)]);
        // it writes i2 and filed the review of i3 in the round: both, each as what it was
        let c = raw(&d.path().join(FLOW_FILE));
        c.execute(
            "INSERT INTO tickets (id, project, item, kind, who, body, at, journaled)
             VALUES ('t9', 'p1', 'i3', 'review', 'seat_a', 'b', '2026-12-12T11:40:00.000Z', 0)",
            [],
        )
        .expect("review");
        db.round_ended(later("r4", 31)).expect("r4");
        assert_eq!(of("i3"), [review("r4", 15)], "reason: review_not_counted");
        assert_eq!(of("i2")[1], write("r4", 16));
        // both asked for: the round once for each role
        assert_eq!(db.rounds_on(&["i2", "i3"]).expect("both").len(), 3);
        // the call is taken back before the next round: nothing of it is the flow's
        db.close("w2".into(), ended("2026-12-12T12:30:00.000Z", 1))
            .expect("close");
        db.calls_turn("seat_a", "2026-12-12T12:40:00.000Z", |_| Ok(Some(vec![])))
            .expect("turn")
            .expect("judged");
        let last = rounds::RoundRow {
            start_at: "2026-12-12T13:00:00.000Z".into(),
            end_at: "2026-12-12T14:00:00.000Z".into(),
            ..a_round("r5", 5)
        };
        assert!(
            db.round_ended(last).expect("r5").is_empty(),
            "reason: a_call_taken_back_counted"
        );
    }

    // RND5 a round with no work of the flow is not kept; a span still open counts to its end;
    // two tasks share it, said once for both, and each of two projects is named (r3 L2)
    #[test]
    fn a_round_is_shared_by_its_tasks_and_none_is_kept_without_one() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        db.create_project(project("p2"), request("kp2", "hp2"))
            .expect("project");
        let of_p2 = NewItem {
            project: "p2".into(),
            ..new_item("j1", None)
        };
        added(add(&db, of_p2));
        assert!(db.round_ended(a_round("r0", 5)).expect("none").is_empty());
        let c = raw(&p);
        let kept: i64 = c
            .query_row("SELECT COUNT(*) FROM rounds", [], |r| r.get(0))
            .expect("count");
        assert_eq!(kept, 0, "reason: a_chat_kept");
        at_work(&db, "w1", "i1", TEN);
        db.close("w1".into(), ended(PAST_TEN, 1)).expect("close");
        at_work(&db, "w2", "j1", PAST_TEN);
        let projects = db.round_ended(a_round("r1", 101)).expect("round");
        let both = BTreeSet::from(["p1".to_owned(), "p2".to_owned()]);
        assert_eq!(projects, both, "reason: a_project_not_told");
        assert_eq!(outputs_on(&db, "i1"), [("r1".to_owned(), Some(51), true)]);
        assert_eq!(outputs_on(&db, "j1"), [("r1".to_owned(), Some(50), true)]);
        let all = db.rounds_on(&["i1", "j1"]).expect("both");
        assert_eq!(all.len(), 1, "reason: one_round_said_twice");
        assert_eq!(all[0].tokens, a_round("r1", 101).tokens);
    }

    // NTS1 (3.3.3) a version 22 file (2.4.5's) opens at V_NOTES with the four tables and their
    // triggers and its rows kept; the rows are only added
    #[test]
    fn a_version_22_file_comes_to_the_notes_version_with_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        turn(&db, "seat_a", vec![want("c1", "claim", "i1")]);
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.pragma_update(None, "user_version", V_CALLS)
            .expect("back to 22");
        drop(c);
        let db = open_at(&p);
        assert_eq!(call_ids(&db.calls_on("seat_a").expect("on")), ["c1"]);
        let c = raw(&p);
        const { assert!(V_CALLS < V_NOTES && V_NOTES <= FLOW_SCHEMA) };
        assert_eq!(table_cols(&c, "notes"), NOTE_COLS);
        assert_eq!(table_cols(&c, "note_sent"), NOTE_SENT_COLS);
        assert_eq!(table_cols(&c, "note_acks"), NOTE_ACK_COLS);
        assert_eq!(table_cols(&c, "note_wakes"), NOTE_WAKE_COLS);
        noted(&db, "n1", "only added");
        assert!(
            refused(c.execute("UPDATE notes SET text = 'x'", [])),
            "reason: the_persons_words_rewritten"
        );
        assert!(refused(c.execute("DELETE FROM notes", [])));
    }

    fn noted(db: &FlowDb, id: &str, text: &str) -> Wrote<notes::NoteRow> {
        let n = notes::NewNote {
            id: id.into(),
            item: "i1".into(),
            text: text.into(),
            by: "page:1".into(),
        };
        db.add_note(n, key(id, id), keep, |r| r.id.clone())
            .expect("note")
    }

    fn taken(db: &FlowDb, seat: &str, session: Option<&str>) -> Vec<(String, bool)> {
        let all = db.notes_take(seat, session, "t").expect("take");
        all.into_iter().map(|g| (g.note.id, g.again)).collect()
    }

    fn one(id: &str, again: bool) -> (String, bool) {
        (id.to_owned(), again)
    }

    // NTS2 (補 r5 M1, L1) a note goes to the seat that writes the task now, once more while it
    // is not answered, and no third time in one conversation; another conversation starts again,
    // one whose id is not known yet does not
    #[test]
    fn a_note_goes_twice_in_one_conversation_and_to_the_writer_alone() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        role(&db, "r1", Role::Write, "seat_a", true);
        role(&db, "r2", Role::Review, "seat_b", true);
        noted(&db, "n1", "blue, not red");
        assert_eq!(
            db.notes_unseen("seat_a", None, "i1").expect("unseen").len(),
            1
        );
        assert!(
            taken(&db, "seat_b", None).is_empty(),
            "reason: to_a_reviewer"
        );
        assert_eq!(taken(&db, "seat_a", None), [one("n1", false)]);
        assert!(db
            .notes_unseen("seat_a", None, "i1")
            .expect("unseen")
            .is_empty());
        assert_eq!(
            taken(&db, "seat_a", Some("s1")),
            [one("n1", true)],
            "reason: not_given_again_or_said_as_new"
        );
        assert!(
            taken(&db, "seat_a", Some("s1")).is_empty(),
            "reason: a_third_time"
        );
        // no answer yet, and the session's id only came to be known: not another conversation
        let open = db.notes_unanswered("seat_a", "p1").expect("open");
        assert_eq!(open.len(), 1);
        // in s2 the one of s1 does not count; the one of no known conversation does
        assert_eq!(taken(&db, "seat_a", Some("s2")), [one("n1", true)]);
        // twice in s2: the first of s3 is none of s3's again
        taken(&db, "seat_a", Some("s2"));
        let of_s3 = db.notes_unseen("seat_a", Some("s3"), "i1").expect("unseen");
        assert!(
            of_s3.is_empty(),
            "precondition: the_first_had_no_conversation"
        );
        noted(&db, "n2", "round, not square");
        for (s, again) in [("s1", false), ("s1", true), ("s2", false)] {
            let got = taken(&db, "seat_a", Some(s));
            assert!(
                got.contains(&one("n2", again)),
                "reason: again_of_another_conversation {s}"
            );
        }
        // another writer: it has its own count
        role(&db, "r3", Role::Write, "seat_c", true);
        assert_eq!(
            taken(&db, "seat_c", None),
            [one("n1", false), one("n2", false)]
        );
        assert!(
            taken(&db, "seat_a", Some("s9")).is_empty(),
            "reason: to_the_one_before"
        );
        // and none is said to wait for it: no answer would carry one
        let waits = db.notes_unseen("seat_a", Some("s9"), "i1").expect("unseen");
        assert!(waits.is_empty(), "reason: waits_for_what_never_comes");
        let with = db.notes_on("i1").expect("on");
        let seats: Vec<&str> = with[0].1.iter().map(|w| w.seat.as_str()).collect();
        assert_eq!(seats, ["seat_a", "seat_c"]);
    }

    // NTS4 (aeb5c cb8179402 L5) two answers at once never count a note as the same time; of two
    // sheets that answer one note the first answer stays
    #[test]
    fn two_at_once_are_two_times_and_the_first_answer_stays() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        role(&db, "r1", Role::Write, "seat_a", true);
        noted(&db, "n1", "blue, not red");
        let mut got: Vec<(String, bool)> = std::thread::scope(|s| {
            let both = [(); 2].map(|()| s.spawn(|| taken(&db, "seat_a", None)));
            both.into_iter()
                .flat_map(|t| t.join().expect("join"))
                .collect()
        });
        got.sort();
        assert_eq!(
            got,
            [one("n1", false), one("n1", true)],
            "reason: the_same_time_twice"
        );
        for (n, how) in [("1", "made it blue"), ("2", "another word")] {
            let ack = notes::NoteAck {
                note: "n1".into(),
                seat: "seat_a".into(),
                how: how.into(),
                lookback: format!("dfl_{n}"),
                at: "t".into(),
            };
            let row = lookback_row(&format!("dfl_{n}"), LOOKBACK_OK);
            db.add_lookback(row, vec![ack], key(n, n), |r| r.id.clone())
                .expect("reason: the_second_sheet_refused");
        }
        let with = db.notes_on("i1").expect("on");
        let ack = with[0].1[0].ack.as_ref().expect("reason: no_answer");
        assert_eq!(ack.how, "made it blue", "reason: the_first_answer_lost");
    }

    // NTS3 (3.3 r3 §4) six notes: five in one answer and the sixth, new, before any again; the
    // characters of one answer are held too
    #[test]
    fn an_answer_carries_five_notes_and_the_new_ones_first() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        role(&db, "r1", Role::Write, "seat_a", true);
        for n in 1..=6 {
            noted(&db, &format!("n{n}"), "short");
        }
        assert_eq!(taken(&db, "seat_a", None).len(), notes::NOTES_AT_ONCE);
        let next = taken(&db, "seat_a", None);
        assert_eq!(
            next[0],
            one("n6", false),
            "reason: a_new_one_waits_for_an_old"
        );
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        role(&db, "r1", Role::Write, "seat_a", true);
        for n in 1..=3 {
            noted(&db, &format!("n{n}"), &"字".repeat(notes::NOTE_TEXT_MAX));
        }
        assert_eq!(
            taken(&db, "seat_a", None).len(),
            2,
            "reason: too_many_characters"
        );
    }

    // DNW-S1 (2.4.5 B §1) a version 21 file (2.4.4's) opens at V_CALLS with the three tables and
    // their triggers and its rows kept; the rows are only added
    #[test]
    fn a_version_21_file_comes_to_the_calls_version_with_its_rows() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_REPORT)
            .expect("back to 21");
        drop(c);
        let db = open_at(&p);
        assert!(db.item("i1").expect("item").is_some(), "reason: a_row_lost");
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        const { assert!(V_REPORT < V_CALLS && V_CALLS <= FLOW_SCHEMA) };
        assert_eq!(table_cols(&c, "seat_calls"), CALL_COLS);
        assert_eq!(table_cols(&c, "seat_calls_sent"), CALL_SENT_COLS);
        assert_eq!(table_cols(&c, "head_seen"), HEAD_SEEN_COLS);
        let turn = db
            .calls_turn("seat_a", "t", |_| Ok(Some(vec![want("c1", "claim", "i1")])))
            .expect("turn");
        assert!(turn.is_some(), "reason: no_turn");
        assert!(
            refused(c.execute("UPDATE seat_calls SET state = 'off'", [])),
            "reason: a_call_rewritten"
        );
        assert!(refused(c.execute("DELETE FROM seat_calls", [])));
    }

    fn want(id: &str, act: &str, item: &str) -> calls::CallWant {
        calls::CallWant {
            id: id.into(),
            key: calls::CallKey {
                item: item.into(),
                act: act.into(),
                about: None,
                step: None,
            },
            how: calls::CALL_LETTER.into(),
            why: calls::CALL_WHY_TURN.into(),
        }
    }

    fn turn(db: &FlowDb, seat: &str, wants: Vec<calls::CallWant>) -> calls::CallTurn {
        db.calls_turn(seat, "t", |_| Ok(Some(wants)))
            .expect("turn")
            .expect("judged")
    }

    fn call_ids(rows: &[calls::CallRow]) -> Vec<&str> {
        rows.iter().map(|r| r.id.as_str()).collect()
    }

    // DNW-S2 (§1) a call that still holds keeps its row; one that does not is off; holding again
    // it is a new row with its own letter; another seat's calls are its own
    #[test]
    fn a_call_taken_back_and_holding_again_is_a_new_one() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        let first = turn(&db, "seat_a", vec![want("c1", "claim", "i1")]);
        assert_eq!(first.opened, ["c1"]);
        let other = turn(&db, "seat_b", vec![want("b1", "claim", "i1")]);
        assert_eq!(call_ids(&other.on), ["b1"]);
        // wanted still, under any id offered: the row stays
        let same = turn(&db, "seat_a", vec![want("c2", "claim", "i1")]);
        assert_eq!(
            call_ids(&same.on),
            ["c1"],
            "reason: a_standing_call_made_again"
        );
        assert!(same.opened.is_empty() && same.closed.is_empty());
        db.call_sent("c1", "t").expect("sent");
        db.call_sent("c1", "t2").expect("sent again is nothing");
        assert_eq!(db.call_sent_at("c1").expect("at").as_deref(), Some("t"));
        assert!(db.calls_unsent("seat_a").expect("unsent").is_empty());
        // taken back
        let none = turn(&db, "seat_a", Vec::new());
        assert_eq!(none.closed, ["c1"], "reason: no_off_row");
        assert!(none.on.is_empty() && db.call_on("c1").expect("on").is_none());
        // and again: a new letter
        let again = turn(&db, "seat_a", vec![want("c3", "claim", "i1")]);
        assert_eq!(call_ids(&again.on), ["c3"]);
        assert_eq!(
            call_ids(&db.calls_unsent("seat_a").expect("unsent")),
            ["c3"],
            "reason: the_second_time_has_no_letter"
        );
        assert_eq!(call_ids(&db.calls_on("seat_b").expect("on")), ["b1"]);
        // the same call twice in one judgement is one
        let twice = vec![want("d1", "done", "i2"), want("d2", "done", "i2")];
        assert_eq!(turn(&db, "seat_c", twice).opened, ["d1"]);
    }

    // DNW-S3 (§1, §4) a call told in the answer has no letter; taken back for the plugin or a
    // seat started again, every call of the seats named is off
    #[test]
    fn a_call_told_in_the_answer_has_no_letter_and_all_can_be_ended() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        let mut told = want("c1", "done", "i1");
        told.how = calls::CALL_REPLY.into();
        turn(&db, "seat_a", vec![told, want("c2", "review", "i2")]);
        assert_eq!(
            call_ids(&db.calls_unsent("seat_a").expect("unsent")),
            ["c2"]
        );
        turn(&db, "seat_b", vec![want("b1", "claim", "i3")]);
        assert_eq!(db.seats_called().expect("seats"), ["seat_a", "seat_b"]);
        let n = db.calls_end(Some("seat_a"), calls::CALL_WHY_CALLED_BACK, "t");
        assert_eq!(n.expect("end"), 2);
        assert_eq!(db.seats_called().expect("seats"), ["seat_b"]);
        let n = db.calls_end(None, calls::CALL_WHY_PLUGIN_OFF, "t");
        assert_eq!(n.expect("end"), 1);
        assert!(db.seats_called().expect("seats").is_empty());
    }

    // DNW-S4 (§1, R25) not read: the rows stay; an error of the judge is the answer and the rows
    // stay; the judge reads the file, and a write or a turn from it is refused, not waited for
    #[test]
    fn a_turn_not_judged_writes_nothing_and_its_judge_only_reads() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        turn(&db, "seat_a", vec![want("c1", "claim", "i1")]);
        let unread = db.calls_turn("seat_a", "t", |_| Ok(None)).expect("turn");
        assert_eq!(unread, None);
        let bad = db.calls_turn("seat_a", "t", |_| Err(StoreError::Invalid("x")));
        assert!(matches!(bad, Err(StoreError::Invalid("x"))));
        assert_eq!(call_ids(&db.calls_on("seat_a").expect("on")), ["c1"]);
        let mut seen = None;
        db.calls_turn("seat_a", "t", |on| {
            seen = Some((
                call_ids(on) == ["c1"],
                db.item("i1")?.is_some(),
                db.call_sent("c1", "t").is_err(),
                db.calls_turn("seat_b", "t", |_| Ok(None)).is_err(),
            ));
            Ok(None)
        })
        .expect("turn");
        assert_eq!(seen, Some((true, true, true, true)));
        // the writer goes on, and so does this thread's writing
        db.call_sent("c1", "t").expect("a write after a turn");
    }

    // DNW-S5 (§3) the head seen last for a done, kept once while it is the same, and again when
    // the work was put back
    #[test]
    fn the_head_seen_last_is_kept_and_the_same_one_once() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        let seen = |id: &str, head: &str| {
            db.head_seen(calls::HeadSeenRow {
                id: id.into(),
                done: "t1".into(),
                head: head.into(),
                at: "t".into(),
            })
            .expect("head")
        };
        assert_eq!(db.head_seen_of("t1").expect("none"), None);
        assert!(seen("h1", "aaa"));
        assert!(!seen("h2", "aaa"), "reason: the_same_head_twice");
        assert!(seen("h3", "bbb") && seen("h4", "aaa"));
        assert_eq!(db.head_seen_of("t1").expect("head").as_deref(), Some("aaa"));
        assert_eq!(db.head_seen_of("t2").expect("none"), None);
    }

    // DNW-S6 (§2) the items a seat is named for now: one it was taken off is not among them
    #[test]
    fn the_items_of_a_seat_are_the_ones_it_is_named_for_now() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        role(&db, "r1", Role::Write, "seat_a", true);
        let of = |seat: &str, r: Role| db.items_of_seat(seat, r).expect("items");
        assert_eq!(of("seat_a", Role::Write), ["i1"]);
        let named = || db.items_named("seat_a").expect("items");
        assert_eq!(named(), ["i1"]);
        assert!(of("seat_a", Role::Review).is_empty());
        assert!(of("seat_b", Role::Write).is_empty());
        role(&db, "r2", Role::Write, "seat_a", false);
        assert!(
            of("seat_a", Role::Write).is_empty(),
            "reason: an_item_taken_off_is_still_its"
        );
        assert!(named().is_empty(), "reason: still_named_in_no_role");
    }

    // DNW-S7 (§2; 18992 r4b L1) 要先有 goes round among the tasks: through what is above them too
    #[test]
    fn a_round_of_needs_is_found_through_the_items_above() {
        let own = |v: &[(&str, &str)]| -> Vec<(String, String)> {
            v.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect()
        };
        let tree: Vec<(String, Option<String>)> = [
            ("o", None),
            ("m1", Some("o")),
            ("m2", Some("o")),
            ("a1", Some("m1")),
            ("a2", Some("m1")),
            ("b1", Some("m2")),
            ("b2", Some("m2")),
        ]
        .iter()
        .map(|(i, up)| ((*i).to_owned(), up.map(str::to_owned)))
        .collect();
        let round = |v: &[(&str, &str)]| needs_round(&tree, &own(v));
        assert_eq!(round(&[]), None);
        assert_eq!(round(&[("a1", "b1"), ("b2", "a2")]), None);
        assert_eq!(round(&[("m2", "m1"), ("a2", "a1")]), None);
        let plain = round(&[("a1", "b1"), ("b1", "a1")]).expect("plain");
        assert_eq!(plain, ["a1", "b1", "a1"]);
        // no line goes round by itself: a1 needs all of m2, and b1 of m2 needs a1
        let up = round(&[("a1", "m2"), ("b1", "a1")]).expect("through m2");
        assert_eq!(up.first(), up.last(), "reason: not_a_round {up:?}");
        for id in ["a1", "m2", "b1"] {
            assert!(up.iter().any(|x| x == id), "reason: {id} not in {up:?}");
        }
        assert!(
            round(&[("m1", "b1"), ("m2", "a1")]).is_some(),
            "reason: what_is_above_not_counted"
        );
    }

    // DDY-S1 (2.6 §2, r2 L1) a version 19 file (2.4's) opens at V_DRY with the two tables and their
    // triggers; a task claimed before it has `real`, one never claimed has no mode; DROP_DRY names
    // 2.6's tables only
    #[test]
    fn a_version_19_file_comes_to_the_dry_version_and_its_started_tasks_are_real() {
        for t in DROP_DRY
            .split(';')
            .filter_map(|s| s.trim().strip_prefix("DROP TABLE "))
        {
            assert!(
                DRY_TABLES.contains(&t),
                "reason: drops_another_features_table {t}"
            );
        }
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        role(&db, "r1", Role::Write, "seat_a", true);
        let claim = file(&db, "t1", TicketKind::Claim, seat("seat_a"));
        assert!(matches!(claim, Wrote::New(_)), "reason: claim_refused");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_CUSTOM)
            .expect("back to 19");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        const { assert!(V_CUSTOM < V_DRY && V_DRY <= FLOW_SCHEMA) };
        assert_eq!(table_cols(&c, "run_modes"), RUN_MODE_COLS);
        assert_eq!(table_cols(&c, "dry_records"), DRY_RECORD_COLS);
        for t in DRY_TABLES {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(
                reuse.contains("append_only"),
                "reason: no_reuse_trigger {t}"
            );
        }
        let real = db.run_mode(&dry::flow_run("i1")).expect("mode");
        assert_eq!(
            real,
            Some(dry::RunMode::Real),
            "reason: started_task_has_no_mode"
        );
        let none = db.run_mode(&dry::flow_run("i_never")).expect("mode");
        assert_eq!(none, None, "reason: a_mode_made_up");
    }

    // DDY-S2 (2.6 §2, r2 M1) a claim starts its task's run as real, once: a claim again keeps it;
    // the row is only added (no UPDATE, no DELETE)
    #[test]
    fn a_claim_starts_its_run_real_once_and_the_mode_never_changes() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        role(&db, "r1", Role::Write, "seat_a", true);
        let run = dry::flow_run("i1");
        assert_eq!(
            db.run_mode(&run).expect("mode"),
            None,
            "reason: mode_before_claim"
        );
        let claim = file(&db, "t1", TicketKind::Claim, seat("seat_a"));
        assert!(matches!(claim, Wrote::New(_)), "reason: claim_refused");
        assert_eq!(db.run_mode(&run).expect("mode"), Some(dry::RunMode::Real));
        let kept = db.run_start(&run, dry::RunMode::Dry, "t").expect("start");
        assert_eq!(kept, dry::RunMode::Real, "reason: mode_changed");
        let c = raw(&p);
        assert!(refused(c.execute("UPDATE run_modes SET mode = 'dry'", [])));
        assert!(refused(c.execute("DELETE FROM run_modes", [])));
    }

    // DDY-S3 (2.6 §2) a dry run's records are kept in order, only added; a run started dry stays
    // dry
    #[test]
    fn a_dry_run_keeps_what_it_would_have_done() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        let started = db
            .run_start("schedule:s1:1", dry::RunMode::Dry, "t")
            .expect("start");
        assert_eq!(started, dry::RunMode::Dry);
        for (n, what) in ["a.log", "b.log"].iter().enumerate() {
            db.dry_record(dry::DryRecordRow {
                id: format!("{}{n}", dry::DRY_ID_PREFIX),
                run: "schedule:s1:1".to_owned(),
                cell: Some("clean".to_owned()),
                action: "trash".to_owned(),
                what: (*what).to_owned(),
                place: "/w".to_owned(),
                size: Some(10),
                at: "t".to_owned(),
            })
            .expect("record");
        }
        let rows = db.dry_records_of("schedule:s1:1").expect("rows");
        let whats: Vec<&str> = rows.iter().map(|r| r.what.as_str()).collect();
        assert_eq!(whats, ["a.log", "b.log"]);
        let c = raw(&p);
        assert!(refused(c.execute("DELETE FROM dry_records", [])));
    }

    // ---- FLOW 2.4: 自己創造格子 (version V_CUSTOM) ----

    /// What a file below [`V_CUSTOM`] does not have (FLOW 2.4): only 2.4's own tables and
    /// triggers; every older-file test takes it away after [`DROP_COUNCIL`].
    const DROP_CUSTOM: &str = "
        DROP TRIGGER custom_cells_no_update; DROP TRIGGER custom_cells_no_delete;
        DROP TRIGGER custom_cells_no_reuse; DROP TABLE custom_cells;
        DROP TRIGGER custom_cell_versions_no_update;
        DROP TRIGGER custom_cell_versions_no_delete;
        DROP TRIGGER custom_cell_versions_no_reuse; DROP TABLE custom_cell_versions;
        DROP TRIGGER custom_cell_proposals_no_update;
        DROP TRIGGER custom_cell_proposals_no_delete;
        DROP TRIGGER custom_cell_proposals_no_reuse; DROP TABLE custom_cell_proposals;
        DROP TRIGGER proposal_marks_no_update; DROP TRIGGER proposal_marks_no_delete;
        DROP TRIGGER proposal_marks_no_reuse; DROP TABLE proposal_marks;
        DROP TRIGGER step_customs_no_update; DROP TRIGGER step_customs_no_delete;
        DROP TRIGGER step_customs_no_reuse; DROP TABLE step_customs;
        DROP TRIGGER guard_answers_no_update; DROP TRIGGER guard_answers_no_delete;
        DROP TRIGGER guard_answers_no_reuse; DROP TABLE guard_answers;
        DROP TRIGGER tool_refusals_no_update; DROP TRIGGER tool_refusals_no_delete;
        DROP TRIGGER tool_refusals_no_reuse; DROP TABLE tool_refusals;";

    const CUSTOM_TABLES: [&str; 7] = [
        "custom_cells",
        "custom_cell_versions",
        "custom_cell_proposals",
        "proposal_marks",
        "step_customs",
        "guard_answers",
        "tool_refusals",
    ];

    // DCU-S1 (2.4 §4) a version 18 file (2.5's) opens at V_CUSTOM with the seven tables and
    // their triggers, its rows kept; DROP_CUSTOM names 2.4's tables only
    #[test]
    fn a_version_18_file_comes_to_the_custom_version_with_every_table() {
        for t in DROP_CUSTOM
            .split(';')
            .filter_map(|s| s.trim().strip_prefix("DROP TABLE "))
        {
            assert!(
                CUSTOM_TABLES.contains(&t),
                "reason: drops_another_features_table {t}"
            );
        }
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.create_project(project("p1"), request("k1", "h1"))
            .expect("create");
        drop(db);
        let c = raw(&p);
        c.execute_batch(DROP_CUSTOM).expect("no 2.4 tables");
        c.execute_batch(DROP_DRY).expect("no 2.6 tables");
        c.execute_batch(DROP_REPORT).expect("no 2.4.4 table");
        c.execute_batch(DROP_FOLDERS).expect("no 2.4.5 B table");
        c.execute_batch(DROP_ROUNDS).expect("no 3.3.4 tables");
        c.execute_batch(DROP_NOTES).expect("no 3.3.3 tables");
        c.execute_batch(DROP_CALLS).expect("no 2.4.5 tables");
        c.pragma_update(None, "user_version", V_COUNCIL)
            .expect("back to 18");
        drop(c);
        let db = open_at(&p);
        let c = raw(&p);
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .expect("version");
        assert_eq!(v, FLOW_SCHEMA, "reason: not_upgraded");
        const { assert!(V_COUNCIL < V_CUSTOM && V_CUSTOM <= FLOW_SCHEMA) };
        assert_eq!(table_cols(&c, "custom_cells"), CU_CELL_COLS);
        assert_eq!(table_cols(&c, "custom_cell_versions"), CU_VERSION_COLS);
        assert_eq!(table_cols(&c, "custom_cell_proposals"), CU_PROPOSAL_COLS);
        assert_eq!(table_cols(&c, "proposal_marks"), CU_MARK_COLS);
        assert_eq!(table_cols(&c, "step_customs"), CU_STEP_COLS);
        assert_eq!(table_cols(&c, "guard_answers"), CU_GUARD_COLS);
        assert_eq!(table_cols(&c, "tool_refusals"), CU_REFUSAL_COLS);
        for t in CUSTOM_TABLES {
            let reuse = trigger_sql(&c, &format!("{t}_no_reuse"));
            assert!(
                reuse.contains("append_only"),
                "reason: no_reuse_trigger {t}"
            );
        }
        assert_eq!(db.projects().expect("list").len(), 1, "reason: rows_lost");
        assert!(db.custom_latest().expect("cells").is_empty());
    }

    /// The general rulebook with an 問你 guarding a custom cell after 寫程式, as version 2.
    fn guarded_book(db: &FlowDb) {
        let mut cells = builtin_cells(BUILTIN_GENERAL);
        let at = cells.iter().position(|c| c.kind == "code").expect("code") + 1;
        let cell = |key: &str, kind: &str, set: (&str, &str)| Cell {
            key: key.into(),
            kind: kind.into(),
            todo: Vec::new(),
            rules: Vec::new(),
            settings: vec![(set.0.to_string(), Setting::Text(set.1.to_string()))],
            exits: Exits::default(),
        };
        cells.insert(
            at,
            cell("g_ssl", "ask", (aib_core::graph::GUARD_FOR, "ssl")),
        );
        cells.insert(
            at + 1,
            cell("ssl", "custom", (aib_core::graph::CUSTOM_CELL, "cc_1")),
        );
        let v = NewVersion {
            rulebook: RULEBOOK_GENERAL.into(),
            base_version: 1,
            cells: CellsFrom::Given(cells_json(&cells)),
            by: "page:1".into(),
        };
        let w = db.add_version(v, key("v2", "v2"), keep, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
    }

    fn step_to(id: &str, after: Option<&str>, from: &str, to: &str) -> StepWrite {
        StepWrite {
            after: after.map(Into::into),
            step: StepRow {
                id: id.into(),
                item: "i1".into(),
                from_cell: from.into(),
                to_cell: to.into(),
                ruleset: RULEBOOK_GENERAL.into(),
                ruleset_version: 2,
                ticket: None,
                prompt: String::new(),
                at: "t".into(),
            },
            close: Vec::new(),
            open: Vec::new(),
            lang: None,
            own: None,
            backfill: None,
            gate: None,
            tested: None,
            over: Vec::new(),
        }
    }

    // DFO-S2 (afb95 2.4.4 碼 L1) the words of a step and the version kept with it are one: a cell
    // changed after its words were read lets no step in on the old ones, and none is left
    #[test]
    fn a_step_with_the_words_of_an_older_version_is_not_written() {
        use super::custom::{CustomEdit, NewCustom};
        let d = tempfile::tempdir().expect("tempdir");
        let db = open_at(&d.path().join(FLOW_FILE));
        with_item(&db);
        guarded_book(&db);
        let n = NewCustom {
            cell: "cc_1".into(),
            name_key: "ssl".into(),
            body_json: r#"{"name":"SSL","todo":"one"}"#.into(),
            by: "page:1".into(),
            from: None,
        };
        let w = db.custom_create(n, key("c1", "c1"), keep, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
        assert!(db
            .move_step(step_to("s1", None, "claim", "code"))
            .expect("s1"));
        let e = CustomEdit {
            cell: "cc_1".into(),
            base_version: 1,
            name_key: "ssl".into(),
            body_json: r#"{"name":"SSL","todo":"two"}"#.into(),
            by: "page:1".into(),
        };
        let w = db.custom_edit(e, key("e1", "e1"), keep, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
        let mut s2 = step_to("s2", Some("s1"), "code", "ssl");
        // the first version's words, and those of a cell that could not be read
        for own in ["cc_1@1", ""] {
            s2.own = Some(own.into());
            assert!(
                !db.move_step(s2.clone()).expect("s2"),
                "reason: words_of_another_version {own:?}"
            );
            let last = db.last_step("i1").expect("read").expect("a step");
            assert_eq!(last.id, "s1", "reason: a_step_left");
        }
        s2.own = Some("cc_1@2".into());
        assert!(db.move_step(s2).expect("s2"));
        assert_eq!(
            db.step_custom("s2").expect("read"),
            Some(("cc_1".to_string(), 2))
        );
    }

    // DCU-S5 (2.4 §1 §3; aeb5c r1 M2, r3 N1, afb95 r3 L3) a step into a custom cell keeps the
    // version it entered at, in its own write; the page's yes on the 問你 keeps the version
    // shown and moves the task into the cell in one transaction, the two versions one; a yes
    // on a step the task left, or on a cell that guards nothing, writes nothing
    #[test]
    fn a_step_into_a_custom_cell_keeps_its_version_and_the_yes_is_one_write() {
        use super::custom::{CustomEdit, GuardPass, NewCustom};
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        with_item(&db);
        guarded_book(&db);
        assert_eq!(
            db.seat_tasks_open("seat_a").expect("open"),
            Vec::<String>::new()
        );
        assert!(matches!(
            role(&db, "r1", Role::Write, "seat_a", true),
            Wrote::New(_)
        ));
        assert_eq!(
            db.seat_tasks_open("seat_a").expect("open"),
            vec!["i1".to_string()]
        );
        let body = r#"{"name":"SSL","todo":"check the date","actions":["outbound"]}"#;
        let n = NewCustom {
            cell: "cc_1".into(),
            name_key: "ssl".into(),
            body_json: body.into(),
            by: "page:1".into(),
            from: None,
        };
        let w = db.custom_create(n, key("c1", "c1"), keep, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
        assert!(db
            .move_step(step_to("s1", None, "claim", "code"))
            .expect("s1"));
        let yes = |k: &str, step: &str| {
            let g = GuardPass {
                item: "i1".into(),
                guard_step: step.into(),
                step_id: format!("s_{k}"),
                by: "page:1".into(),
                ..GuardPass::default()
            };
            db.guard_pass(g, key(k, k), keep, |_| String::new())
                .expect("guard")
        };
        assert!(
            matches!(
                yes("y0", "s1"),
                Wrote::Refused(FlowRefused::Answer { status: 409, .. })
            ),
            "reason: yes_on_a_cell_that_guards_nothing"
        );
        let s2 = step_to("s2", Some("s1"), "code", "g_ssl");
        assert!(db.move_step(s2).expect("s2"));
        assert_eq!(
            db.step_custom("s2").expect("read"),
            None,
            "reason: ask_kept_a_version"
        );
        let e = CustomEdit {
            cell: "cc_1".into(),
            base_version: 1,
            name_key: "ssl".into(),
            body_json: body.replace("outbound\"", "outbound\",\"push\""),
            by: "page:1".into(),
        };
        let w = db.custom_edit(e, key("e1", "e1"), keep, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "{w:?}");
        let Wrote::New(done) = yes("y1", "s2") else {
            panic!("reason: yes_refused");
        };
        assert_eq!(done.answer.version, 2);
        assert_eq!(done.answer.classes, r#"["outbound","push"]"#);
        assert_eq!(done.step.to_cell, "ssl");
        let kept = db.step_custom(&done.step.id).expect("read");
        assert_eq!(
            kept,
            Some(("cc_1".to_string(), 2)),
            "reason: versions_differ"
        );
        let answer = db.guard_answer("s2").expect("read").expect("answer");
        assert_eq!(answer.version, 2);
        assert!(
            matches!(yes("y2", "s2"), Wrote::Refused(FlowRefused::StepMoved)),
            "reason: yes_on_a_step_left"
        );
        let c = raw(&p);
        assert!(refused(
            c.execute("UPDATE guard_answers SET version = 1", [])
        ));
        assert!(refused(c.execute("DELETE FROM step_customs", [])));
    }

    fn cn_row(id: &str) -> CouncilRow {
        CouncilRow {
            id: id.into(),
            project: "p1".into(),
            item: "i1".into(),
            cell: None,
            station: Some("plan".into()),
            settings_json: "{}".into(),
            by: "page:1".into(),
            opened_ms: 1000,
            opened_at: "t0".into(),
        }
    }

    fn cn_member(council: &str, member: &str, excluded: Option<&str>) -> CouncilMemberRow {
        CouncilMemberRow {
            id: format!("{council}:{member}"),
            council: council.into(),
            member: member.into(),
            kind: MEMBER_SEAT.into(),
            brand: "claude".into(),
            excluded: excluded.map(str::to_owned),
            at: "t0".into(),
        }
    }

    fn cn_answer(council: &str, member: &str) -> CouncilAnswerRow {
        CouncilAnswerRow {
            id: format!("a:{council}:{member}"),
            council: council.into(),
            member: member.into(),
            text: "go".into(),
            words: 2,
            at_ms: 2000,
            at: "t1".into(),
        }
    }

    fn cn_mark(council: &str, member: &str, kind: &str) -> CouncilMarkRow {
        CouncilMarkRow {
            id: format!("k:{council}:{member}:{kind}"),
            council: council.into(),
            member: member.into(),
            kind: kind.into(),
            by: "aibd".into(),
            at_ms: 3000,
            at: "t2".into(),
        }
    }

    // DCN-S2 (2.5 §2; 18992 r1 L2) council_apply reads and writes in one transaction: a refusal
    // writes nothing; what it wrote is there for the next decision; a second answer of a member,
    // a second mark of a kind and a second conclusion are refused by the file itself
    #[test]
    fn a_council_is_read_and_written_in_one_transaction() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        let members = vec![
            cn_member("c1", "seat_a", None),
            cn_member("c1", "seat_b", None),
            cn_member("c1", "seat_w", Some(EXCLUDED_AUTHOR)),
        ];
        db.open_council(cn_row("c1"), members).expect("open");
        let got = db.council("c1").expect("read").expect("there");
        assert_eq!(got.members.len(), 3);
        assert_eq!(got.members[2].excluded.as_deref(), Some(EXCLUDED_AUTHOR));
        assert!(db.council("nope").expect("read").is_none());
        let none = db.council_apply("nope", |_| Ok(CouncilWrite::default()));
        assert_eq!(none.expect("apply"), Err(COUNCIL_MISSING));
        let no = db.council_apply("c1", |_| Err("answer_too_late"));
        assert_eq!(no.expect("apply"), Err("answer_too_late"));
        assert!(db
            .council("c1")
            .expect("read")
            .expect("c1")
            .answers
            .is_empty());
        let w = CouncilWrite {
            answers: vec![cn_answer("c1", "seat_a")],
            ..CouncilWrite::default()
        };
        let after = db.council_apply("c1", move |_| Ok(w)).expect("apply");
        assert!(after.expect("written").answer("seat_a").is_some());
        // the second decision reads the first one's answer in its own transaction
        let seen = db.council_apply("c1", |rows| {
            if rows.answer("seat_a").is_some() {
                Err("already_answered")
            } else {
                Ok(CouncilWrite {
                    marks: vec![cn_mark("c1", "seat_a", CN_TIMED_OUT)],
                    ..CouncilWrite::default()
                })
            }
        });
        assert_eq!(seen.expect("apply"), Err("already_answered"));
        let c = raw(&p);
        let again = c.execute(
            "INSERT INTO council_answers (id, council, member, text, words, at_ms, at)
             VALUES ('a2', 'c1', 'seat_a', 'x', 1, 1, 't')",
            [],
        );
        assert!(refused(again), "reason: two_answers_of_a_member");
        let w = CouncilWrite {
            marks: vec![cn_mark("c1", "", CN_SUMMARIZER_CALLED)],
            ..CouncilWrite::default()
        };
        db.council_apply("c1", move |_| Ok(w))
            .expect("apply")
            .expect("called");
        let twice = c.execute(
            "INSERT INTO council_marks (id, council, member, kind, by, at_ms, at)
             VALUES ('k2', 'c1', '', 'summarizer_called', 'aibd', 1, 't')",
            [],
        );
        assert!(refused(twice), "reason: a_mark_twice");
        for t in COUNCIL_TABLES {
            assert!(keeps_rows(&c, t), "{t}");
        }
        assert!(refused(
            c.execute("UPDATE council_answers SET text = 'y'", [])
        ));
        assert!(refused(
            c.execute("UPDATE councils SET settings_json = '[]'", [])
        ));
    }

    // DCN-S4 a council row is written once, and two things say so each on its own: the trigger
    // of its table (append_only) and the table's UNIQUE. With both there the trigger answers
    // first, so the UNIQUE is asked with the trigger taken away.
    #[test]
    fn a_council_row_is_kept_once_by_its_trigger_and_by_its_table() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        drop(open_at(&p));
        let c = raw(&p);
        // table, what names the row (its first column is the one the UNIQUE speaks of), the rest
        let rows = [
            (
                "council_members",
                ["council, member", "'c1', 'seat_a'"],
                ["kind, brand, at", "'seat', 'claude', 't'"],
            ),
            (
                "council_answers",
                ["council, member", "'c1', 'seat_a'"],
                ["text, words, at_ms, at", "'x', 1, 1, 't'"],
            ),
            (
                "council_marks",
                ["council, member, kind", "'c1', '', 'summarizer_called'"],
                ["by, at_ms, at", "'aibd', 1, 't'"],
            ),
            (
                "council_conclusions",
                ["council", "'c1'"],
                ["verdict, body_json, by, at", "'go', '{}', 'seat_a', 't'"],
            ),
            (
                "council_sends",
                ["council, member", "'c1', 'seat_a'"],
                [
                    "brand, text, text_sha256, chars, est_usage, ticket, by, at_ms, at",
                    "'codex', 'x', 'h', 1, 1, 'k', 'owner', 1, 't'",
                ],
            ),
            (
                "council_combos",
                ["name_key", "'c1'"],
                ["name, members_json, by, at", "'C1', '[]', 'owner', 't'"],
            ),
        ];
        for (t, [key, named], [cols, rest]) in rows {
            let add = |named: &str, id: &str| {
                let sql =
                    format!("INSERT INTO {t} ({key}, id, {cols}) VALUES ({named}, '{id}', {rest})");
                c.execute(&sql, [])
            };
            assert_eq!(add(named, "r1").expect("first"), 1, "{t}");
            assert!(refused(add(named, "r2")), "reason: trigger_lets_two {t}");
            c.execute_batch(&format!("DROP TRIGGER {t}_no_reuse;"))
                .expect("trigger away");
            let said = match add(named, "r2") {
                Ok(_) => panic!("reason: table_lets_two {t}"),
                Err(e) => e.to_string(),
            };
            let first = key.split(',').next().unwrap_or_default();
            let unique = format!("UNIQUE constraint failed: {t}.{first}");
            assert!(said.contains(&unique), "reason: not_by_unique {t}: {said}");
            // the same words under another name go in: it was the row's name that was refused
            let other = named.replace("'c1'", "'c2'");
            assert_eq!(add(&other, "r3").expect("another name"), 1, "{t}");
        }
    }

    // DDY-2b (18992 2.6 r1 L1, aeb5c 2.6 L3) the tables the version steps write version 1 from
    // never change: a file made today starts as one made before. A change is a new constant.
    #[test]
    fn the_built_in_tables_are_frozen() {
        let was = [
            (
                BUILTIN_GENERAL,
                "19978186d5b41ad1acf6e9945a0a2ff8621a3585a5760446dff5672028ba6cdf",
            ),
            (
                BUILTIN_FAST,
                "290ba422c8c11aa511101e47ce9f3e0746b446c4cdbfc903d27dbc36441da8da",
            ),
            (
                BUILTIN_STRICT,
                "ff2af4448ed4061e6c1904889fdb118f2094658b77f09305aed0d072c90df7b7",
            ),
        ];
        for (table, sha) in was {
            assert_eq!(
                sha256_hex(&builtin_json(table)),
                sha,
                "reason: frozen_table_changed"
            );
        }
    }

    // DCN-S3 (2.5 §2) a council is open until one of its ends is written; combos keep a name once
    #[test]
    fn a_council_is_open_until_it_ends_and_a_combo_name_is_kept_once() {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path().join(FLOW_FILE);
        let db = open_at(&p);
        db.open_council(cn_row("c1"), vec![cn_member("c1", "seat_a", None)])
            .expect("open c1");
        db.open_council(cn_row("c2"), vec![cn_member("c2", "seat_a", None)])
            .expect("open c2");
        let open: Vec<String> = db
            .councils_open()
            .expect("open")
            .into_iter()
            .map(|r| r.council.id)
            .collect();
        assert_eq!(open, ["c1", "c2"]);
        // a member's mark is not an end; the council's too_few is
        for (member, kind) in [("seat_a", CN_TIMED_OUT), ("", CN_TOO_FEW)] {
            let w = CouncilWrite {
                marks: vec![cn_mark("c1", member, kind)],
                ..CouncilWrite::default()
            };
            db.council_apply("c1", move |_| Ok(w))
                .expect("apply")
                .expect("marked");
        }
        let open: Vec<String> = db
            .councils_open()
            .expect("open")
            .into_iter()
            .map(|r| r.council.id)
            .collect();
        assert_eq!(open, ["c2"], "reason: ended_council_still_open");
        assert!(db.council("c1").expect("read").expect("c1").ended());
        assert_eq!(db.councils_of("p1").expect("of").len(), 2);
        let combo = |id: &str, name: &str| CouncilComboRow {
            id: id.into(),
            name: name.into(),
            name_key: name.to_lowercase(),
            members_json: "[]".into(),
            by: "page:1".into(),
            at: "t".into(),
        };
        assert!(db.add_council_combo(combo("b1", "Two")).expect("first"));
        assert!(!db.add_council_combo(combo("b2", "two")).expect("same name"));
        assert_eq!(db.council_combos().expect("combos").len(), 1);
    }
}
