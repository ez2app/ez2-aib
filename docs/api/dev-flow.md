# AI Dev Flow API (`ai-dev-flow`, API 1)

FLOW 1.1 part 1 (做法 r2), 1.2 (做法 r3), 5.1.4, the tree by hand (甲段其餘 做法 r2 §A), 3.4.0, waiting for disk space (甲段其餘 做法 r2 §C), 6.1, the person's acceptance with 不對 sent back to the writer (甲段其餘 做法 r2 §E), 4.1, from the talk to a draft (乙段 做法 r3), and 5.1.1-5.1.3, the draft broken down into four layers, its order and 先不做 (乙段 做法 r3). The built-in plugin `ai-dev-flow`; the code is `crates/aibd/src/dev_flow.rs` (projects), `crates/aibd/src/dev_flow_api.rs` (items, tickets, roles, the verdict), `crates/aibd/src/dev_flow_resource.rs` (waiting for disk space) `crates/aibd/src/dev_flow_talk.rs` (the talk, its points and drafts) and `crates/aibd/src/dev_flow_split.rs` (the breakdown).

This file is a contract: a route, an act and an act's field listed here must exist in aibd (`dev_flow::tests::every_route_and_act_in_the_doc_exists`, `dev_flow_api::tests::every_route_act_and_field_in_the_doc_exists`). Entries are only added, never taken away or renamed; a field added to an act is not a break.

## Who may call

- The reads: a confirmed paired page or the start-up token (a seat's token is refused by the guard).
- The acts, one fixed table (`dev_flow_api::who_may`):

| Act | The built-in page in this pairing | A seat's token |
|---|---|---|
| `act dev_flow_project_create` | yes | 403 `page_only` |
| `act dev_flow_item_add` | yes | 403 `page_only` |
| `act dev_flow_item_edit` | yes | 403 `page_only` |
| `act dev_flow_ticket_file` | yes (the author is `person`) | only on an item it is named on: a claim or a done when it writes the item, a review when it reviews it; else 403 `not_assigned` |
| `act dev_flow_item_assign` | yes | 403 `page_only` |
| `act dev_flow_accept` | yes (`ok` and `not_ok`) | 403 `page_only` |
| `act dev_flow_item_move` | yes | 403 `page_only` |
| `act dev_flow_item_skip` | yes | 403 `page_only` |
| `act dev_flow_item_recheck` | yes | 403 `page_only` |
| `act dev_flow_merge_back` | yes | 403 `page_only` (an AI never merges its own work) |
| `act dev_flow_talk_open` | yes | 403 `page_only` |
| `act dev_flow_collector_set` | yes | 403 `page_only` |
| `act dev_flow_point_put` | yes (`who` is `person`) | the project's collector (收整理) only, a member of the talk's thread now; else 403 `not_collector`. Never `human_page` (403 `human_page_is_the_page`) |
| `act dev_flow_talk_view` | yes (the route below reads the same) | yes: a member of the talk reads the words, anyone else `{len, sha256}` |
| `act dev_flow_draft_make` | yes | 403 `page_only` |
| `act dev_flow_draft_confirm` | yes, through the owner's window | 403 `page_only` (an AI never confirms a draft) |
| `act dev_flow_breakdown_submit` | 403 `not_breaker` | the project's breaker (拆解席) only, a member of the talk's thread now; else 403 `not_breaker` |
| `act dev_flow_breakdown_ask` | yes (重拆) | 403 `page_only` |
| `act dev_flow_breaker_set` | yes | 403 `page_only` |
| `act dev_flow_how_to_test_confirm` | yes, through the owner's window | 403 `page_only` (an AI never confirms its own 怎麼試) |
| `act dev_flow_item_defer` | yes | 403 `page_only` |
| `act dev_flow_item_undefer` | yes | 403 `page_only` |
| `act dev_flow_item_needs_set` | yes | 403 `page_only` |

- A user folder page and a pairing carried over an update get 403 `page_only` on every act.
- A host seat's and a site seat's token are refused before this by their own closed lists (no `dev_flow_*` act on either).
- The seat is the token's: a `seat_id` in a body is not read.

## Answers every route and the act share

| Status | `code` | When |
|---|---|---|
| 409 | `plugin_off` | the plugin is switched off |
| 503 | `dev_flow_unavailable` | `<data>/dev-flow.sqlite` did not open at start; `message` is the reason (empty file, no version, damaged, written by a newer AIB) |

Going back to an older AIB (afb95 REVIEW 81e770d4f N2): `dev-flow.sqlite` is version 6 from 3.1 (5 from 甲段其餘 E). An AIB whose own version is lower does not open it and does not touch it (`written by a newer AIB`): every dev-flow route and act answers 503 `dev_flow_unavailable`, the rest of aibd runs; the projects, tickets and reviews come back as they were when the newer AIB runs again. A version swap's 退回 section says this; nobody lowers the file's version by hand.

A refusal is `{code, message, request_id}`. `GET /api/v1/version` has `capabilities.ai_dev_flow = {"api": 1, "reads": [route, ...], "acts": [act, ...]}` only while the plugin is on; the page reads it, not the version.

## A project

| Field | Type | |
|---|---|---|
| `id` | text | `dfp_` and 16 hex digits |
| `name` | text | 1-200 characters |
| `station` | text | `draft` when created |
| `budget_milli` | number or null | null when created |
| `ruleset` | text | `builtin:general` |
| `rev` | number | 1 when created |
| `tree_rev` | number | 1 when created |
| `created_at` | text | UTC, `YYYY-MM-DDTHH:MM:SS.mmmZ` |

## Routes

### `GET /api/v1/dev-flow/projects`

`{"projects": [project, ...]}`, oldest first.

### `GET /api/v1/dev-flow/projects/{id}`

The project, or 404 `not_found`.

## Acts (`POST /api/v1/act`)

### `act dev_flow_project_create`

Body: `{"type": "dev_flow_project_create", "name": text, "idem_key": text}`; no other key (400 `unknown_field`). Fields: `field dev_flow_project_create.type`, `field dev_flow_project_create.name`, `field dev_flow_project_create.idem_key`.

- `name`: 1-200 characters, no space at either end, no control or direction character (400 `name`).
- `idem_key`: 1-64 printable ASCII characters (400 `idem_key`).
- 200 `{"project": project}`.
- The same caller with the same `idem_key` and the same body: the first answer again, nothing written. Another body: 409 `idem_conflict`.
- It writes the event `dev_flow.project.created` (see Events). The name is never in the event.

## An item

| Field | Type | |
|---|---|---|
| `id` | text | `dfi_` and 16 hex digits |
| `project` | text | its project's id |
| `parent` | text or null | the item it is under; null under the project |
| `level` | number | 1 under the project, at most 3 |
| `ord` | number | its place among its siblings, from 1 |
| `name` | text | 1-200 characters |
| `how_to_test` | text | 1-4000 characters, lines allowed; the lines of `tests` in force, one a line |
| `est_min` | number or null | expected minutes, 1-10000 |
| `skip_at`, `skip_why` | text or null | when and why the item was put aside (先不做); null while it is not |
| `ruleset` | text or null | null: the project's |
| `rev` | number | 1 when added, one more each edit and when put aside (a move leaves it) |
| `tests` | array | 怎麼試 a line a number: `[{"n": number, "text": text}, ...]` by `n` (see below) |

### The lines of 怎麼試 (`tests`)

- An item's `how_to_test` is kept a line a row, each under a number `n` of that item; the first lines are numbered from 1 in their order, blank lines left out (a file written before is numbered so when it opens).
- A number stays with its line: its text may change and the number does not. A line taken off leaves its number empty; no line is numbered again, and a new line takes the next number the item never had. So "line 3" means the same line for good (3.1's 「同一行」 is this number).
- Rows are only added: a changed line is a new row under the same number, a line taken off a row that says so.

## A ticket

`{id, project, item, kind, who, body, at}`. `id` is `dft_` and 16 hex digits; `kind` is `claim`, `done`, `review` or `verdict`; `who` is the seat's id, or `person` for the page; `body` is text (a verdict's is the JSON text `{"verdict": "ok", "done_ticket", "done_ticket_sha256"}` or `{"verdict": "not_ok", "done_ticket", "lines"}`). A ticket's body is an AI's words: the page shows it as plain text only.

### The three forms (FLOW 3.1 做法 r3 §2; `crates/aibd/src/dev_flow_tickets.rs`)

A claim's, a done's and a review's `body` is its form as JSON text, read with no key it does not take (400 `unknown_field`, R29); text that is not one is 400 `ticket_form`. Each text is 1-4000 characters, each list 1-200 entries. The form holds only what the AI says; what AIB checks itself is never in it (a `head`, a field's kind: `unknown_field`).

| Form | Keys | Not filed (400) |
|---|---|---|
| claim | `task` (the item's id), `words` (what it will do, in its own words), `how_to_test`, `files` (the paths it will change, as git prints them; a folder ends with `/`), `rules` (DEV-RULES numbers, `R25`) | a box blank: `ticket_blank` with `field`; `task` another item: `ticket_task`; a path with `..`, `/` in front or `\`: `ticket_files`; a rule not `R` and 1-3 digits: `ticket_rules` |
| done | `did`, `lines` (`[{"n", "saw"}]`: each line of 怎麼試 in force by its number, what it saw trying it), `not_tried`, `ran`, `read_only`, `platforms` (the last three lines, R21) | a box blank: `ticket_blank`; a line of 怎麼試 not there: `lines_short` with `lines` (the numbers missing); a number not one of them, or twice: `line_unknown` |
| review | `verdict` (`pass` or `fail`), `lines` (`[{"n", "ok", "saw"}]`, every line of 怎麼試), `rules` (the rules it checked, 「Rnn 核過」), `ran`, `read_only`, `platforms` | as a done's; `pass` with a line not ok, or `fail` with none: `verdict` |

What AIB fills in for each ticket (read with `GET /api/v1/dev-flow/items/{id}`, `checks`) is `{name: {"kind", "value", "why"?}}`; `kind` is AIB's: `checked` (AIB核過), `said` (AI 說的: a record of the same user, R24, never let through on its own), `cannot` (沒辦法核, `why` says which: `no_base`, `repo_unsafe`, `head_unreadable`, `bad_name`, `git`). A field AIB cannot check is 409 `cannot_check` with `fields` (`{name: why}`), and the ticket is not filed (R25).

| Ticket | AIB's fields |
|---|---|
| claim | `head` (the seat's committed head, kept under `refs/aibd/dev-flow/<ticket>/claim` in the author's repository), `previous_open` (the seat's tasks not handed in), `needs_open`, `ruleset` (`{"ruleset", "version"}`) |
| done | `head` (kept under `…/<ticket>/done`), `claim_head` (the task's first claim's head, 7.1.2 6.1: a claim filed again later does not move it), `files` (what 合回 would bring between the two: `git log --name-only <done> ^<claim> ^HEAD` in the author's repository), `out_of_scope` (範圍外: those the claim did not name; listed and marked, not refused), `before_claim` (7.1.2 6.1: what the seat committed before that claim and 合回 brings too, `<claim> ^HEAD` counted the same way in the author's repository, its `HEAD` as it was when the done was filed (afb95 N2: a later look may list less); listed and marked red, not refused), `test_files` (under `tests/` or `knives/`, `*_test.rs`, `*.test.*`, or a Rust file with `mod tests` at that head), `uncommitted` (`not_counted`: what is not committed is not in 合回), `test_runs` (`said`: the test commands `work_audit` heard the seat run between the claim and the done, as run: `cargo test`, `cargo nextest`, `knives-*.sh`; each `{"command", "result"}`, 7.1.2 6.2: `result` is `green` or `red` from the tool's own exit code as `work_audit` heard it (`seat.command_ran`'s `failed`, never the AI's word), or `unclear` (看不出紅綠) when the exit code may be another program's: the command has a pipe `|`, a list `;` `&&` `||`, a lone `&` (run in the background: not beside `>` or `<`), a second line (`\n`, `\r`), or was cut short in the record; a redirect (`2>&1`, `&>file`, `>&2`, `>file`) keeps the test's own code. A run kept as text only, before 6.2, reads as `unclear`. A knives script's green means every knife bit, not that tests passed), `writer` |
| review | `done`, `head` (the done's), `head_now` (the writer's head as its `.git` reads, as files), `writer` |

git runs only in the author's repository after `repo_safe`, with hooks off; the seat's own copy is read as files.

## A role

`{id, item, role, seat, active, set_by, at}`: `role` is `write` or `review`; rows are only added. The seats in a role are each seat's last row in it, when that row is `active`. Several seats may review one item.

## Routes past a project

### `GET /api/v1/dev-flow/projects/{id}/items`

`{"project": id, "tree_rev": number, "items": [item, ...]}`: every item of the project with its `tests`, by level, then parent, then `ord`, read at the same moment as `tree_rev` (send that `tree_rev` with a move). 404 `not_found` for no such project.

### `GET /api/v1/dev-flow/items/{id}`

`{"item": item, "cell": text or null, "ruleset": text, "tickets": [the last 20 tickets], "roles": {"write": [seat, ...], "review": [seat, ...]}, "progress": progress, "sent_back": sent_back or null, "checks": {ticket id: {"head", "about", "verdict", "fields"}}, "review": review}`, or 404 `not_found`.

`sent_back` (甲段其餘 §E) is the item's last 不對, null when it has none: `{"ticket", "item", "done_ticket", "lines", "saw", "writer", "writer_name", "told", "at", "open"}`. `ticket` is the verdict's id; `lines` the numbers of 怎麼試 that failed; `saw` what the person saw (the person's words: the page shows them as plain text); `writer` the seat it went back to (the latest named to write; null when none was) and `writer_name` that seat's name then; `told` whether that seat was there (open, not archived) and was given the note below; `open` whether its done ticket is still the item's latest (a new done ticket answers it). `told` false: the page says 等 <writer_name> 回來; another writer is the person's own `dev_flow_item_assign`.

`checks` is AIB's own fields of each ticket (above); `about` is the claim a done is filed on (its task's latest; what it brings is counted from the task's first claim, `claim_head`), the done a review is on. `review` (3.1 §5) is `{"done", "head", "need", "passed": [seat, ...], "waiting": [seat, ...], "lit", "moved", "now_unread", "sent_back": [{"n", "times"}, ...]}`: the latest done and its head; the seats whose pass counts; the review list's seats with no review on that head yet (the page says 等 … 審); `lit` when 合回 may be pressed; how often each line of 怎麼試 was sent back. 7.1.2 6.3: when the passes would light it, the writer's head is read now (its copy's `.git` as plain files: no git, no link followed, at most 4 KiB a ref and 4 MiB `packed-refs`): another head than the one the passes are on is `moved` true and `lit` false (the page says 審過之後又改了,要重交完成單); not readable is `now_unread` true and `lit` false (R25). Only a hint: 合回 still merges the head the passes are on, and the seat's merge checks it again.

`progress` (甲段其餘 做法 r2 §B, 3.2.1 / 3.2.2; `crates/aibd/src/dev_flow_resume.rs`) is what the task does now and the time it took, from its step moves and the spans of its run `task:<id>`:

| Field | Type | |
|---|---|---|
| `cell` | text or null | the cell of its last step move; before any, the cell of its running span; null when neither |
| `state` | text | `idle` (no span running), `working`, `waiting`, `waiting_back` (after a stop, the AI is on its way back: 7.1.2 6.4, the wait runs until the seat's own first action heard after the flow's note was delivered, `seat.command_ran` or `seat.file_changed`, and work from then; the page says 等 AI 動作 and 從第一個動作算起, and a CLI that gives no action events waits until its next ticket), `waiting_callback` (after a crash: 中斷,等你叫回; only the person calls it back), `interrupted` (the plugin is off), `wait_resource` (等資源: held before a step for want of disk space), `waiting_you` (等你按: it waited 24 hours for space; only the person's 「再看一次」 looks again), `unknown` (a span kind a newer AIB wrote) |
| `since` | text or null | when the running span began (its length is not reckoned here: the page shows the time) |
| `ms` | number | the ended spans' lengths, every kind |
| `work_ms` | number | the ended work spans' lengths |
| `estimated` | bool | some length was reckoned from the wall clock (across a restart) |
| `cells` | `[{"cell", "ms"}, ...]` | the ended spans' lengths cell by cell, in the order the cells were first worked |
| `resource` | object or null | the task held for disk space (甲段其餘 §C), null when it is not: `{"state": "waiting" or "asked", "from", "to", "since", "at", "need_gb", "free_gb", "short_gb"}`. `from` → `to` is the step it was about to take; `since` when the wait began (wall clock); `free_gb` null when the free space could not be read (counted as not enough); `short_gb` how much is missing, rounded up to 0.1 GB and never 0, null when not readable |

`waiting_callback` is this aibd's mark, made again at each start from the spans: a seat revive did not bring back (a crash, `aibd_restart`; or no rejoin) leaves its task so, and aibd opens no seat for it. The page's 重開 of that seat lifts it.

### Waiting for disk space (等資源, 甲段其餘 做法 r2 §C)

- A claim says how much disk space its task needs (`need_gb` below). Before a step (the step machine's, 3.1) aibd reads the free space of the disk its data folder is on; not enough, or not readable, and the task is held: `progress.state` `wait_resource`, its work span ends and a `wait_resource` span runs. A task whose claim named no need is never held.
- It is looked at again before a step, when a seat files a ticket on it, when the person sends `act dev_flow_item_recheck`, and on the timer `dev_flow.resource_wait` (every 5 minutes, there only while a task waits; `docs/perf/timers.md`). Room again: the wait span ends and the step goes on (`dev_flow.step.moved`). Still short: nothing is written. Waited 24 hours (wall clock): `waiting_you`, the wait span becomes a wait, and `dev_flow.ask` with `why` `resource_24h`; from then on only `act dev_flow_item_recheck` looks again.
- A wake reads the space and takes that way on, nothing else: no seat opened, nothing sent, no model, no network.
- aibd started again reads the waiting tasks from its file: one past its 24 hours is `waiting_you` at once, the rest are watched again. The plugin off: the timer ends and the tasks stay waiting; on again, they are watched again.

### `GET /api/v1/dev-flow/items/{id}/tickets`

`{"tickets": [ticket, ...]}`, in the order filed.

### `GET /api/v1/dev-flow/items/{id}/steps`

`{"steps": [{id, item, from, to, ruleset, ruleset_version, ticket, prompt, at}, ...]}`, in the order written.

### `GET /api/v1/dev-flow/items/{id}/spans`

`{"spans": [{id, run, cell, who, kind, start_at, last_alive, end_at, ms, estimated, result}, ...]}` of the run `task:<id>`, in the order written.

## Acts past a project

Every act takes `idem_key` (1-64 printable ASCII characters), kept per caller: the page's key and a seat's are never each other's. The same caller with the same key and body gets the first answer again and nothing is written; another body is 409 `idem_conflict`. Kept under the key: a write done, and a refusal that says the request is wrong (`revision_mismatch`, `too_deep`, `reviewer_is_author`, `reviewer_is_writer`, `item_cycle`, `already_skipped`, `test_line_missing`). Not kept: a refusal of the moment (`not_found`, `not_assigned`, `no_done_ticket`, `content_changed`) and anything the owner's window says. A key no act takes is 400 `unknown_field`.

### `act dev_flow_item_add`

Fields: `field dev_flow_item_add.type`, `field dev_flow_item_add.project`, `field dev_flow_item_add.parent` (optional), `field dev_flow_item_add.name`, `field dev_flow_item_add.how_to_test`, `field dev_flow_item_add.est_min` (optional), `field dev_flow_item_add.idem_key`. 200 `{"item": item}`; 404 `not_found` (no such project or parent); 400 `too_deep` (under an item of level 3), `name`, `how_to_test`, `est_min`.

### `act dev_flow_item_edit`

Fields: `field dev_flow_item_edit.type`, `field dev_flow_item_edit.item`, `field dev_flow_item_edit.rev`, `field dev_flow_item_edit.name`, `field dev_flow_item_edit.how_to_test`, `field dev_flow_item_edit.est_min`, `field dev_flow_item_edit.tests`, `field dev_flow_item_edit.idem_key`; at least one of name, how_to_test, est_min and tests. 200 `{"item": item}`; 409 `revision_mismatch` with `expected_revision` (the rev now).

- `tests`: every line wanted after the edit, `[{"n": number, "text": text}, ...]`; a line with `n` keeps that number (its text may change), a line without `n` is new and takes the next number the item never had, a line in force left out is taken off (its number stays empty). Each `text` 1-4000 characters, no space at either end, no line break, control or direction character; at least one line, 4000 characters in all (400 `how_to_test`); each `n` 1 or more and named once (400 `invalid_request`); an `n` not in force is 409 `test_line_missing` with `line`, nothing changed. A key a line does not take is 400 `unknown_field`.
- `how_to_test` and `tests` are not sent together (400 `invalid_request`). `how_to_test` alone is cut into lines: a line with the very text of a line in force keeps its number, any other is new, a line in force not in it is taken off.

### `act dev_flow_item_move`

Fields: `field dev_flow_item_move.type`, `field dev_flow_item_move.item`, `field dev_flow_item_move.parent` (optional; left out or null: under the project), `field dev_flow_item_move.position` (its place among its new siblings, 1 the first; past the last, the last), `field dev_flow_item_move.tree_rev` (the project's, as read), `field dev_flow_item_move.idem_key`. The page only.

- 200 `{"item": item}`: the item and what is under it moved together; both lists of siblings placed 1, 2, … again; the project's `tree_rev` one more; the item's `rev` stays.
- 409 `revision_mismatch` with `expected_revision` (the project's tree_rev now) when the tree changed since it was read: two pages that read the same tree and move two items under each other, the second is refused. Read the tree again.
- 409 `item_cycle`: under itself, or under an item that sits under it. Checked in the same transaction as the move.
- 400 `too_deep`: the item or what is under it would sit more than 3 levels under the project. 400 `position` (below 1); 404 `not_found` (no such item, or a parent not in the same project).

### `act dev_flow_item_skip`

Fields: `field dev_flow_item_skip.type`, `field dev_flow_item_skip.item`, `field dev_flow_item_skip.rev`, `field dev_flow_item_skip.why` (1-200 characters, no space at either end, no control character; 400 `why`), `field dev_flow_item_skip.idem_key`. The page only.

- 200 `{"item": item}` with `skip_at` (the time of the request) and `skip_why`; `rev` one more. The item is never deleted and nothing under it changes.
- 409 `revision_mismatch` with `expected_revision`; 409 `already_skipped` (put aside already). This part has no way back from 先不做 (§A names time and reason only).

### `act dev_flow_ticket_file`

Fields: `field dev_flow_ticket_file.type`, `field dev_flow_ticket_file.item`, `field dev_flow_ticket_file.kind` (`claim`, `done` or `review`), `field dev_flow_ticket_file.body` (1-16384 bytes, the kind's form above), `field dev_flow_ticket_file.need_gb` (optional, a claim only: the disk space the task needs, in GB (10^9 bytes), at least 0.1 and at most 100000; 400 `need_gb` otherwise; kept with the claim, the last claim's counts; the seat's own estimate, which a later claim may lower: a hint that holds a step for space, not a floor the seat cannot get under), `field dev_flow_ticket_file.idem_key`. 200 `{"ticket": ticket}`; 403 `not_assigned`; 409 `no_done_ticket` (a review with no done ticket), `reviewer_is_author` (a review by the seat that filed the latest done ticket, or writes it when the person filed it: seat ids are compared, which keeps code and flow from mistakes and is no guard against an AI).

**The step machine** (3.1 §2, §4; `crates/aibd/src/dev_flow_steps.rs`): a ticket moves its task only when it is complete, and the ticket, AIB's fields, the step and its time spans are written in one transaction (a task that moved meanwhile: 409 `step_moved`, file it again). The cells: a claim moves a task in no cell to `code`; a done in `code` moves it to `review_other` when every task of its small item has handed in (each task's reviewers are then called, one note a done), else to `lookback` (the first ones do not wait; 2.2 r3); a done handed in again after the work changed (a new head) is taken in `review_other` and `lookback` too; a review in `review_other` or `lookback` with `fail` moves the task back to `code`; the pass that lights 合回 moves it from `review_other` to `lookback`. More 409s: `wrong_cell` (`cell`: the ticket does not move the task from there), `previous_not_done` (`items`: a claim while the seat has a task in `code`), `no_claim`, `nothing_new` (a done again on the same head), `head_moved` (`want`, `now`: the work changed after the done; it is handed in again first), `no_test_record` (a pass on a done whose test record does not let it pass, 7.1.2 6.2: every test command that can be told, the same command being the whole text the same, must be green on its last run, and one at least green; red first and green after on the same command passes. The answer names `red`, the commands whose last run is red, and `unclear`, those that cannot be told, with `hint` `run_alone`: the writer runs the test command alone, no pipe, one line, and hands the done in again. The page marks each run red or 看不出紅綠 and says so in four languages), `no_writer`. No step machine running (the file not opened), or its time keeper not joined yet (7.1.2 6.5: the spans a stop left are joined before any ticket, `Keeper::joined`; an interruption still running counts as not joined): 503 `dev_flow_unavailable`, nothing filed (no ticket, no step, no span). Held for disk space (below), the ticket is filed and the step waits.

A review that fails is sent back with its lines: the step's words name them by number with their text, and the writer gets a note (below). The person's 不對 sends it back the same way (`dev_flow_accept`); the step's words name whichever of the two was filed last. The same line sent back a third time asks the person (`dev_flow.ask`, `why` `sent_back_3`; a notice only).

### `act dev_flow_merge_back`

Fields: `field dev_flow_merge_back.type`, `field dev_flow_merge_back.item`, `field dev_flow_merge_back.idem_key`. The page only (規格 8): the person's 合回 of an item whose `review.lit` is true, read again when it is pressed (3.1 §5): (a) on the head of the item's latest done, passes from different seats, at least `need` (2 in this build); (b) each of those seats in the item's review list now and not its writer; (c) a seat's last review on that head is its only one. A pass on an older head never counts. Not lit: 409 `merge_not_ready` with `review`. Lit: the writer seat's 合回 (`seat_merge_back`'s), with the head the passes are on expected: aibd gives it, never the page; work committed after it is not merged (409 `head_moved`, `seat_merge_back`'s answer; the page has its own words for it, 7.1.2 6.3). The local branch only: not pushed, no PR (R4-R8).

### `act dev_flow_item_recheck`

Fields: `field dev_flow_item_recheck.type`, `field dev_flow_item_recheck.item`, `field dev_flow_item_recheck.idem_key`. The page only: the person's 「再看一次」 on a task waiting for disk space (`wait_resource` or `waiting_you`).

- One look at the free space, kept under the key as any act. 200 `{"item": id, "looked": "not_held" | "resumed" | "short" | "asked", "readable": bool or null, "short_gb": number or null}`: `not_held` the task is not held (nothing to look at), `resumed` there is room and the step went on, `short` still not enough (nothing written), `asked` it had waited 24 hours and is now `waiting_you`.
- 404 `not_found` (no such item); 503 `dev_flow_unavailable` when the wait could not be read.

### `act dev_flow_item_assign`

Fields: `field dev_flow_item_assign.type`, `field dev_flow_item_assign.item`, `field dev_flow_item_assign.role` (`write` or `review`), `field dev_flow_item_assign.seat`, `field dev_flow_item_assign.cancel` (optional, true takes the seat off), `field dev_flow_item_assign.idem_key`. 200 `{"role": role}`; 409 `reviewer_is_writer` (a seat named to review the item it writes, or the other way).

- 409 `seat_not_open` (甲段其餘 §D, R25): naming a seat (not `cancel`) that the main database does not have, or has archived; nothing is written and nothing is kept under the key. Taking a seat off (`cancel`) needs no open seat.
- The row's `set_by` is the page that sent it (the person); a seat's token is 403 `page_only`, and aibd never names a seat on its own.

### The team opened after 同意 (甲段其餘 §D, 5.2.3)

No act of its own: the page does it with the two above. The person picks who writes and who reviews an item (brand, permission, persona and model as `GET /api/v1/version` and `GET /api/v1/personas` list them) and presses 「同意,開始做」, which only queues and asks no fingerprint. The page then opens each pick in turn with the workspace's own opener, `seat_open` on `POST /api/v1/act` (the checks of `POST /api/v1/seats/open`, which a page credential cannot call); a dgrs seat answers 202 with its own fingerprint ticket, one window a seat and never one for all, and the page waits for the `owner.answer` event with that ticket (no polling) before it sends the same body and key again with `ticket`. A pick not opened (the window declined or timed out, the brand missing or not signed in, the dgrs switch off) is 沒開 on the page; the others still open and nothing is taken back. Only an opened seat is then named on the item with `dev_flow_item_assign` (its role as picked, its seat id as aibd answered).

### `act dev_flow_accept`

Fields: `field dev_flow_accept.type`, `field dev_flow_accept.item`, `field dev_flow_accept.verdict` (`ok` or `not_ok`), `field dev_flow_accept.ticket` (the resend only), `field dev_flow_accept.lines` (`not_ok` only), `field dev_flow_accept.saw` (`not_ok` only), `field dev_flow_accept.idem_key`. No other key: the page names no done ticket and no hash (400 `unknown_field`).

- The verdict is on the item's latest done ticket, which aibd finds itself; 409 `no_done_ticket` when there is none.
- `not_ok` (不對, 甲段其餘 §E): no window. `lines` names the lines of 怎麼試 that failed, 1-100 numbers, each 1 or more and once (400 `lines`); `saw` what the person saw, 1-2000 characters, lines allowed, no other control or direction character (400 `saw`); either missing is 400. A number not in force on the item is 409 `test_line_missing` with `line`, nothing written. `lines` or `saw` with `ok` is 400 `invalid_request`.
  - 200 `{"ticket": verdict, "sent_back": sent_back}` (see `GET /api/v1/dev-flow/items/{id}`): the verdict and its row are written in one transaction, then `dev_flow.ticket.filed` (`kind` `verdict`) and `dev_flow.item.sent_back`.
  - The task goes back to `code` (寫程式): the step machine moves it from the review step it waits in (`review_other` or `lookback`), with its own `dev_flow.step.moved`, worked by the writer. The step's words name the lines that failed by number with their text and the verdict's id, never what the person saw. A task in no review step (its done held for disk space, say) is not moved; the 不對 stands. No step machine running: only logged. The writer is the seat named to write most lately.
  - That seat there (open, not archived): one note in AI Dev Flow's own voice (below). Not there, or none named: no note, `told` false.
- `ok`: the owner's OS window only (owner check `dev_flow.accept`, category ProjectRuling). The first send is 202 `{"done": false, "ticket", "reason": "owner_check_pending", "sha8", "words", "object", "wait_event": "owner.answer"}` and is kept nowhere. The page waits for the `owner.answer` event on `/api/v1/events/stream` (no polling) and sends the same body with `ticket`; the key's hash leaves `ticket` out, so it is the same request. Then 200 `{"ticket": verdict}`, once.
- The window binds `{item, verdict: "ok", done_ticket, done_ticket_sha256}`, the latest done ticket's id and whole SHA-256, made again by aibd on the resend: a done ticket filed in between (the same text too) is 409 `content_changed`, nothing written; pressed again, the window shows the new one. The window's object is `驗收通過 · 完成單 <first 8 of the hash> · <project · item>`: aibd's words and the 8 characters first, the names cleaned and cut to 40 characters after them. The ticket's text is never in the window.
- The window's own ends: 403 with owner_ok's word (`pair_touch_busy`, `pair_touch_cooling`, `pair_touch_limited`, `owner_check_unavailable`), 403 `denied`, 403 `expired`; none is kept under the key.
- No window on this machine (Linux has none; the owner check's switch off): 403 `owner_check_unavailable`, nothing changes. On Linux the verdict `ok` cannot be given.

## The talk and its draft (FLOW 4.1, 乙段 做法 r3)

A project's talk is one free thread of the threads API (`thread_open`, `thread_send`, the thread's own reads and limits; aibd calls it, never changes it). Beside it, `dev-flow.sqlite` (version 10, `aib_store::flow::V_DRAFTS`) keeps five tables, each only added to: `project_threads` (the project's thread and its collector, a row a change), `points` (a row a rev), `drafts` (a row a version), `draft_locks` (a draft's one lock) and `point_puts` (each write of a point, for its event). Nothing here calls an AI model: a draft is made by aibd from the points.

### `GET /api/v1/dev-flow/projects/{id}/talk`

`{"project", "talk", "points", "drafts"}`. `talk` is null before `dev_flow_talk_open`, else `{"thread_id", "collector", "set_by", "at"}`. Each point is its last rev `{"id", "rev", "text", "state", "source", "post_id", "quote", "who", "at", "earlier"}`, `earlier` its earlier revs the same way, oldest first. Each draft `{"id", "version", "sha256", "made_at", "locked_at", "locked_by", "open_left", "rows"}`, `open_left` the rows still `open` (還有 N 件沒定), each row `{"point", "rev", "item", "text", "quote", "said_by", "state", "source", "post_id", "who", "at"}`.

The person's words (a point's `text` and `quote`, a row's `item`, `text`, `quote`) are given as the threads API gives a post's text: to the built-in page and to a member of the thread now (a dgrs seat: a quoted post as a dgrs seat reads it, the page's own words with this machine's dgrs switch on, an AI's words its own only). A user folder page and a seat not a member get `{"len", "sha256"}` instead. Unknown project: 404 `not_found`.

| Field | Values |
|---|---|
| `state` | `decided` (已定), `open` (還沒定), `not_this_version` (這一版不做) |
| `source` | `human_post` (the person said it in the talk: `post_id` and `quote`), `human_page` (the person wrote the row on the page), `ai_suggest` (an AI's idea) |
| `said_by` | `you` (words of the person's), `ai` (an AI's idea), `ai_agreed` (an AI's idea the person agreed to on the page) |

### `act dev_flow_talk_open`

`talk_field dev_flow_talk_open.project`, `talk_field dev_flow_talk_open.members` (1-32 seat ids, each once, the collector first), `talk_field dev_flow_talk_open.lang` (`zh-TW`, `en`, `ja`, `ko`: the language of the collector's fixed words; none, `zh-TW`), `talk_field dev_flow_talk_open.idem_key`. A project with a talk: 200 `{"talk", "existing": true}`, nothing opened. Opens of one project run one at a time inside AIB (18992 r1 L2), so two sends at once open one thread and the second gets it. Else aibd opens a thread titled with the project's name through `thread_open` (its checks and its refusals as they are), writes the talk with the first member as the collector, and posts the collector's fixed words in the thread as itself (`system:aibd`, `flow: "collector_intro"`; calls nobody; the four languages are `ui.devflow.talk.collector_intro` in `docs/i18n/GLOSSARY-aib2.json`): 200 `{"talk", "existing": false}`.

### `act dev_flow_collector_set`

`talk_field dev_flow_collector_set.project`, `talk_field dev_flow_collector_set.seat`, `talk_field dev_flow_collector_set.idem_key`. The seat is a member of the talk's thread now, else 400 `collector_not_member`; no talk: 404 `no_talk`. A new row; the seat collecting before is refused from then on. 200 `{"talk"}`.

### `act dev_flow_point_put`

`talk_field dev_flow_point_put.project`, `talk_field dev_flow_point_put.id` (none: a new point; a point's id: its next rev), `talk_field dev_flow_point_put.rev` (with `id`: the rev read; another is 409 `revision_mismatch` with `expected_revision`), `talk_field dev_flow_point_put.text` (1-2000 characters), `talk_field dev_flow_point_put.state`, `talk_field dev_flow_point_put.source`, `talk_field dev_flow_point_put.post_id`, `talk_field dev_flow_point_put.quote`, `talk_field dev_flow_point_put.idem_key`. 200 `{"point"}`; event `dev_flow.point.put` (the page reads again on it).

- A seat: the collector and a member of the thread now, or 403 `not_collector`, answered before any quote is read (an answer about the words would tell a seat that cannot read the post what is in it).
- A seat never sends the next rev of a row whose last rev the person wrote (the page's own row, or an AI's idea the person agreed to): 403 `person_row_is_the_page`, its words and its state alike (afb95 r1 M1). Its own rows it changes.
- `human_post` takes `post_id` and `quote` (and only it does): the post is in the talk's thread and is the person's own from the built-in page (as `threads::host_reads` says), and the quote is 4-2000 characters of it word for word: else 400 `decided_needs_your_words`. The quote is whole sentences or clauses: it starts at the post's start or after one of `。．.！!？?` or a line break (not after `、;；`, aeb5c r2 L1: a list's later item would lose the 不做 before it), and ends at the post's end, or before or with one of `。．.！!？?;；、` or a line break (white space aside); a piece cut inside a sentence is 400 `quote_cuts_a_sentence` (afb95 r1 L1). Words that stand more than once are read where the quote stands on those marks. A dgrs seat quotes only a post it reads (403 `not_collector` else).
- `decided` is the person's: `human_post` whose quote is not in a sentence ending with a question mark (400 `question_not_decision`; whether a sentence is a question beyond its mark is for the person to see), `human_page` (the page only), or the page's agreement to an AI's idea: `ai_suggest` and `decided` with `id` and `rev` from the page, the row keeps `ai_suggest` and `who` is the page. Otherwise `ai_suggest` is `open` or `not_this_version` (400 `ai_suggest_not_decided`).
- A settled `human_post` quoting the same post and words as another point: 409 `already_point` with that `point` (one point a thing).
- No talk: 404 `no_talk`; no such point: 404 `point_not_found`; agreeing to a point that is not an AI's: 409 `not_an_ai_point`.

### `act dev_flow_talk_view`

`talk_field dev_flow_talk_view.project`. A seat's read of the route above, by the same rule (a member reads the words). Nothing is written.

### `act dev_flow_draft_make`

`talk_field dev_flow_draft_make.project`, `talk_field dev_flow_draft_make.idem_key`. The next version (1, 2, …) from the last rev of each point not `not_this_version`, in the order the points were first put: `item` the text's first sentence, `text` the AI's writing, `quote` the person's words word for word (a `human_page` row: its own text), `said_by`, `state`, `who`, `at`. `sha256` is the SHA-256 of the rows' JSON as kept. 200 `{"draft"}`; event `dev_flow.draft.made`. A draft has no act that changes it.

### `act dev_flow_draft_confirm`

`talk_field dev_flow_draft_confirm.project`, `talk_field dev_flow_draft_confirm.version`, `talk_field dev_flow_draft_confirm.sha256` (the whole hash the page shows), `talk_field dev_flow_draft_confirm.ticket` (the resend after the window), `talk_field dev_flow_draft_confirm.idem_key`.

- Before the window: no such draft 404 `draft_not_found`; locked already 409 `draft_locked`; not the latest version, or another hash, 409 `draft_changed`; rows that do not read 500 `draft_unreadable` (18992 r1 N2: the window never shows a count it did not read; the route gives such a draft `open_left` null).
- The owner's OS window only (owner check `dev_flow.draft_confirm`, category ProjectRuling, R24). The first send is 202 with the ticket, `owner_check_pending`, `sha8`, `words`, `object`, `open_left` and `wait_event` `owner.answer`, kept nowhere; the page waits for `owner.answer` (no polling) and sends the same body with `ticket` (the key's hash leaves `ticket` out). Then 200 `{"draft"}` locked, once; event `dev_flow.draft.locked`.
- The window's object is `確認草稿 · 草稿 <first 8 of the hash> · 還有 N 件沒定,沒定的也一起鎖住 · <project>` (the third part only when N is not 0; the name cleaned and cut to 20 characters). The window binds `{project, version, sha256}`, made again by aibd on the resend: a draft made in between is 409 `draft_changed`, nothing locked.
- The window's own ends as the verdict's: 403 with owner_ok's word, 403 `denied`, 403 `expired`; none is kept under the key. No window on this machine: 403 `owner_check_unavailable`.

## The breakdown (FLOW 5.1.1-5.1.3, 乙段 做法 r3)

A confirmed draft broken down into four layers: 總綱 `outline` (level 1) → 大項目 `major` (2) → 小項目 `minor` (3) → 任務 `task` (4), kept as items of the project (`crates/aibd/src/dev_flow_split.rs`; `dev-flow.sqlite` version 13 adds the append-only tables `breakdowns`, `item_marks`, `item_prereqs`, `defers`, `project_breakers`, nothing else changes). A breakdown is the project's next version (1, 2, …); an older one stays and reads.

**The tree now** (18992 r1 L1) is the latest breakdown's items and the items the page added after it; before any breakdown, every item of the project. `GET /api/v1/dev-flow/projects/{id}/items`, a claim (`dev_flow_ticket_file`, kind `claim`, on an item of an older version: 409 `not_current`) and 5.2 read only it. Numbers 1, 1.1, 1.1.1 are the page's, counted from the order; never kept.

When a draft is confirmed, aibd sends the breaker (the talk's collector unless the page named another) one note in the flow's voice (`system:flow`), send key `flow-split:<draft id>` (once a draft): the project's and the draft's ids, the act and the rules the AI keeps that aibd does not check (one AI finishes a task; a shared base is its own item first; a saved thing has a 「重新打開還在」 line; 人看). Never a word of the talk.

### `GET /api/v1/dev-flow/projects/{id}/breakdown`

The tree now: `{"project", "tree_rev", "breakdown" (the latest: `id`, `version`, `draft_version`, `who`, `at`, `rows_skipped` [{row, why}], `order_hint`; null before any), "versions", "items", "needs" (the 要先有 in force), "defers" (every 先不做 and 加回來 of the items now, in the order written), "breaker" ({seat, member, set_by}; `member` false: the page says so, 18992 r1 N1), "started" (a claim filed: 重拆 is closed), "by_flow" (`system:flow`), "totals" ({tasks, minutes, deferred, deferred_minutes}: the tasks to do and their minutes, the tasks put aside, themselves or above, and theirs)}`. Each item is the item as `GET /api/v1/dev-flow/items/{id}` gives it with `key`, `from_rows`, `part`, `shared_base`, `too_big`, `tests_sha256` (of its 怎麼試 as kept), `tests_locked` and `deferred` (its 先不做 row; null when it is not put aside itself). With `?version=N` (1 or more; any other key 400 `unknown_field`): that version's breakdown and its items as it made them (404 `breakdown_not_found`). The AI's words only: no word of the talk.

### `act dev_flow_breakdown_submit`

`split_field dev_flow_breakdown_submit.type`, `split_field dev_flow_breakdown_submit.project`, `split_field dev_flow_breakdown_submit.draft_version` (the latest version, confirmed: else 404 `draft_not_found`, 409 `draft_changed` or 409 `draft_not_confirmed`), `split_field dev_flow_breakdown_submit.items` (1-500), `split_field dev_flow_breakdown_submit.rows_skipped` ([{`split_field dev_flow_breakdown_submit.row`, `split_field dev_flow_breakdown_submit.why` (1-200 characters)}]), `split_field dev_flow_breakdown_submit.idem_key`. An item: `split_field dev_flow_breakdown_submit.key` (1-64 letters, digits, `_`, `-`; once), `split_field dev_flow_breakdown_submit.parent_key` (none for the outline), `split_field dev_flow_breakdown_submit.level` (`outline`, `major`, `minor`, `task`), `split_field dev_flow_breakdown_submit.name` (1-200 characters), `split_field dev_flow_breakdown_submit.from_rows` (ids of rows of this draft version, R33), `split_field dev_flow_breakdown_submit.part` (1-200 characters: which part of those rows), `split_field dev_flow_breakdown_submit.how_to_test` (lines, at most 20, each 1-300 characters), `split_field dev_flow_breakdown_submit.minutes` (1-6000), `split_field dev_flow_breakdown_submit.shared_base`, `split_field dev_flow_breakdown_submit.needs` (at most 20 keys).

- The breaker's token only, a member of the thread now; the page and any other seat 403 `not_breaker`, before anything of the tree is read.
- aibd checks before anything is written; a rule broken is 400 `breakdown_invalid` with `index` (the item's place in `items`, from 0), `key` and `rule`: `items`, `key`, `key_twice`, `level`, `outline_one` (one outline), `parent`, `parent_level` (a major under the outline, a minor under a major, a task under a minor), `name`, `part` (a minor has one), `from_rows` (a minor names at least one), `from_rows_not_in_draft`, `how_to_test_lines`, `how_to_test_line`, `minutes`, `needs_count`, `needs_unknown`, `needs_self`, `needs_related` (one above or under it), `rows_skipped_row`, `rows_skipped_twice`, `rows_skipped_why`. A round of needs: 400 `needs_cycle` with `round` (the keys). A row of the draft no minor names and `rows_skipped` does not explain: 400 `row_dropped` with `rows` (aeb5c r1 M2). An unknown key, in the body or an item: 400 `unknown_field`.
- More than 3 lines of 怎麼試: taken and marked `too_big` (太大). Items with `shared_base` go first among their siblings, the rest as handed in; where that moved the AI's order the answer has `order_hint` [{parent_key, given, kept}].
- Written in one transaction: the breakdown, its items (ids `<breakdown id>-<n>`, n the place as handed in), their lines, marks and 要先有; one event `dev_flow.breakdown.made`. 200 `{"breakdown", "order_hint"}`. A task of the project claimed: 409 `already_started` (重拆 is closed). An item keyed as one whose 怎麼試 the person confirmed keeps that 怎麼試 and its lock; another is 403 `how_to_test_locked` with the `key`.

### `act dev_flow_breakdown_ask`

`split_field dev_flow_breakdown_ask.project`, `split_field dev_flow_breakdown_ask.idem_key`. 重拆: the breaker's note of the latest confirmed draft again (send key `flow-split:<draft id>:<16 hex of the request>`). Nothing is written. 200 `{"asked": {seat, member}}`; no talk 404 `no_talk`; the latest draft not confirmed 409 `draft_not_confirmed`; a claim filed 409 `already_started`.

### `act dev_flow_breaker_set`

`split_field dev_flow_breaker_set.project`, `split_field dev_flow_breaker_set.seat`, `split_field dev_flow_breaker_set.idem_key`. A member of the talk's thread now, else 400 `breaker_not_member` (18992 r1 N1); no talk 404 `no_talk`. A new row. 200 `{"breaker"}`.

### `act dev_flow_how_to_test_confirm`

`split_field dev_flow_how_to_test_confirm.item` (a minor item, else 400 `not_minor`), `split_field dev_flow_how_to_test_confirm.sha256` (`tests_sha256` as read; another 409 `how_to_test_changed`), `split_field dev_flow_how_to_test_confirm.ticket`, `split_field dev_flow_how_to_test_confirm.idem_key`. The owner's OS window only (owner check `dev_flow.how_to_test_confirm`, category ProjectRuling, R24), as `dev_flow_draft_confirm`: 202 with the ticket first, then the resend with `ticket`. The object is `確認怎麼試 · 怎麼試 <first 8 of the hash> · <item name>` (cut to 20 characters); the window binds `{item, how_to_test_sha256}`. Locked already with the same hash: 200 `{"locked", "already": true}`, no window. Then 200 `{"locked"}`.

### `act dev_flow_item_move` on a broken-down tree

The same act (above). Once the project has a breakdown, an item changes its place among the items under the same parent only: another `parent` is 400 `move_across_parents` (the second version may move across). The numbers follow the order.

### `act dev_flow_item_defer`

`split_field dev_flow_item_defer.item`, `split_field dev_flow_item_defer.reason` (0-200 characters), `split_field dev_flow_item_defer.tree_rev` (another 409 `revision_mismatch`), `split_field dev_flow_item_defer.running_ok`, `split_field dev_flow_item_defer.idem_key`. 先不做: the item and all under it go aside, a row with the parent and place it had. Each item above whose every child is then aside goes too, as the flow's own (`who` `system:flow`, `reason` `all_tasks_deferred`). One major item stays: a 先不做 that would leave none, the flow's own counted, is 409 `last_major` and nothing is written (aeb5c r1 L1). Aside already (itself or above): 409 `already_deferred`; not of the tree now: 409 `not_current`.

- A task a seat works now (its span running): 409 `item_running` with `running` [{item, who, cell, n}] (`n`: 第 N 格, claim 1, code 2, review_other 3, lookback 4), nothing written. The page's confirm row says 「它正在做第 N 格(格名)」; the person's 確認 sends the same body with `running_ok: true` (aeb5c r1 M1). Then its span ends with result `interrupted` in the 先不做's own transaction (18992 r1 L3; a span that moved meanwhile 409 `step_moved`, nothing written), and the seat gets a 請停 note in the flow's voice (send key `flow-stop:<defer id>:<span id>`; its work folder and branch stay). From then on a ticket on it is 409 `item_deferred` and no held step moves.
- 200 `{"defers", "stopped"}`.

### `act dev_flow_item_undefer`

`split_field dev_flow_item_undefer.item`, `split_field dev_flow_item_undefer.tree_rev`, `split_field dev_flow_item_undefer.idem_key`. 加回來: the item comes back to the place it had. An item above it the flow put aside comes back with it, a row each (`reason` `back_with_task`, aeb5c r1 M3); one the person put aside is 409 `parent_deferred` (bring that one back first) and nothing is written. Not put aside itself: 409 `not_deferred`. A task whose span the 先不做 ended, still in that cell, gets a work span in it again and its seat a note (send key `flow-back:<undefer id>`), unless the seat works another task now. 200 `{"defers", "resumed"}`.

### `act dev_flow_item_needs_set`

`split_field dev_flow_item_needs_set.item`, `split_field dev_flow_item_needs_set.needs`, `split_field dev_flow_item_needs_set.active` (default true; false takes it off), `split_field dev_flow_item_needs_set.idem_key`. Both of the tree now (409 `not_current`); never the item, one above or under it (400 `needs_bad`); never a round (400 `needs_cycle` with `round`). A new row. 200 `{"need"}`.

## The summary and the team (FLOW 5.2.1, 5.2.2, 5.2.4, 乙段 5.2 做法 r3b)

AIs of several brands each read the whole breakdown once; aibd merges what they found with what it finds itself, says whether the order should change first and gives each fix as one press. Then the team: which seat writes which minor item (`crates/aibd/src/dev_flow_summary.rs`, `crates/aibd/src/dev_flow_team.rs`; `dev-flow.sqlite` version 14 adds the append-only tables `summary_rounds`, `summary_findings`, `summaries`, `summary_goes`, `team_plans`, nothing else changes).

**A round** reads with 1-5 brands, each one whose read-only seat opens on this machine now (`pipe_modes` has `safe`). The page opens one read-only seat a brand through `seat_open` (no work folder, persona `aib000`) and names it to aibd; aibd checks the seat (open, of that brand, read-only) and records its model as the seat has it (none: null, never made up). Each seat is given the same words once (send key `flow-summary:<round id>:<brand>`): a fixed head, then the breakdown's own words as one JSON array in the tree's order, each item's `id`, `place`, `parent`, `level`, `key`, `name`, `part`, `how_to_test` (lines), `needs` (ids), `minutes`, `from_rows` (ids only) and `deferred`. Never a word of the talk, a quote, a draft row or a skipped row's why (R32; aeb5c r3 L1). N is the characters of that array. The seat answers in one fenced json block (the first): `{"headline": "ok" | "change", "findings": [{kind, items, text?, fix?: {action, items}}]}`, no other key. At most 64 KiB, 100 findings and 50 items a finding: more, no block or another shape is 讀不懂 (`unreadable`), never cut and never asked again (18992 r2 N1). A finding is taken when its kind is `missing_prereq`, `wrong_order`, `waits`, `longest`, `earliest`, `reviews` or `deferred`, its items are of the tree now, its text is at most 500 characters and its fix fits (`undefer`: one item put aside itself; `swap`: two items of one parent; `front`: one item, or two of one parent); else it is listed refused with why. aibd records the reply as its own (R33) and closes the seat through the seat's close path (`dev_flow_summary`). A brand ends as `replied`, `unreadable`, `timeout`, `not_opened` or `failed` (with why). A round ends 20 minutes after it starts at the latest (timer `dev_flow.summary_wait`); the brands left are `timeout` then.

**The summary** is written once every brand ended: AIB's own findings first (要先有 in force: the item needed is put aside ⇒ `missing_prereq`, fix `undefer` of the item put aside; it comes after the item that needs it ⇒ `wrong_order`, fix `swap` when they share a parent), then each brand's. Findings with the same kind, items and fix are one row (`by` the brands and their models, `texts` their words, `aib` true when AIB found it too); another kind or fix is another row. `headline` `change` when a row of `missing_prereq` or `wrong_order` has a fix (先改 N 個地方再開始), else `ok` (順序可以). It keeps the tree_rev the round started at and the one at its end: not the same, or the tree moved since, is `stale` (順序改過了，要重新算; aeb5c r3b N1). A fix is pressed through the acts there are (`dev_flow_item_undefer`, `dev_flow_item_move` among one parent with the tree_rev), so it moves the tree_rev too.

### `GET /api/v1/dev-flow/projects/{id}/summary`

`{"project", "tree_rev", "chars" (N now; null before a breakdown), "wait_secs", "brands" [{brand, read, why}], "running" (the round without a summary: {id, brands, named, ended, tree_rev, due_unix, at}; how many brands ended, never what they said), "summaries"}`, the latest first. A summary: `{id, round, at, breakdown_version, headline, changes, rows_n, prev_rows_n (the summary before it; null for the first), rows, tree_rev, tree_rev_end, stale_at_end, stale, brands [{brand, model, ended, reason, refused}], goes}`.

### `act dev_flow_summary_start`

`summary_field dev_flow_summary_start.type`, `summary_field dev_flow_summary_start.project`, `summary_field dev_flow_summary_start.brands` (1-5 brands of AIB, each once: else 400 `brand_unknown`; one with no read-only seat here 400 `brand_cannot_read` with `brand`), `summary_field dev_flow_summary_start.tree_rev` (another 409 `revision_mismatch`), `summary_field dev_flow_summary_start.chars` (N as the confirm row showed 「讀 N 字 × M 家」; another 409 `summary_changed` with `chars`), `summary_field dev_flow_summary_start.idem_key`. The built-in page only. No breakdown: 409 `no_breakdown`; words longer than one message to a seat: 400 `too_long_to_read`; a round of the project running: 409 `summary_running` (18992 r1 L1). 200 `{"round"}`.

### `act dev_flow_summary_seat`

`summary_field dev_flow_summary_seat.round`, `summary_field dev_flow_summary_seat.brand` (one the round asked; else 400 `brand_not_in_round`), `summary_field dev_flow_summary_seat.seat` (open: else 409 `seat_not_open`; of the brand: else 400 `seat_not_brand`; read-only: else 400 `seat_not_read_only`), `summary_field dev_flow_summary_seat.why` (no seat: a code word, the brand is `not_opened`), `summary_field dev_flow_summary_seat.idem_key`. Once a brand (409 `brand_named`); a round with its summary 409 `round_ended`; no round 404 `round_not_found`. 200 `{"heard": {brand, seat, model, ended, at}}`; the words go to the seat after the answer.

### `act dev_flow_summary_go`

`summary_field dev_flow_summary_go.summary` (no such summary 404 `summary_not_found`), `summary_field dev_flow_summary_go.idem_key`. 「還是照這樣開始」: a row with how many order rows the person saw. 200 `{"go": {id, summary, seen, who, at}}`.

**The team** is the project's versions (1, 2, …) of `{seats [{name, brand, model, model_default, persona, brain, role, minors}], reviewer {…}, adds {roles, personas, brains}}`. A writer's brand opens a seat that changes files on this machine now (`pipe_modes` has `work`, counted when the act comes, never the list of brands; 18992 r1 M1: claude; codex on macOS only); else 400 `brand_cannot_write` with `why` `read_only_here` (這個品牌在這台只能開只讀席). The reviewer's brand opens a read-only seat (400 `brand_cannot_read`). A model of the brand's list (400 `model_unknown`); none: the brand's default now, or null when the brand never said one (開了才知道; r3 L2). A writer's role is not 審查 `reviewer` nor 旁聽 `observer` (400 `role_not_for_writer`); the reviewer's is 審查, 驗收 `verifier` or a role the person added (400 `role_not_for_reviewer`). A persona of the cards and a brain of the list, or `new:<name>` of this version's `adds` (400 `persona_unknown`, `brain_unknown`). Each minor item of the tree now in one seat (400 `minor_unknown`, `minor_twice`), every one not put aside in one (400 `minor_unassigned`). A breakdown version not the latest: 409 `breakdown_changed`. An add is only written in the plan; the page makes it when the person presses 同意，開始做 (甲段 5.2.3).

### `GET /api/v1/dev-flow/projects/{id}/team`

`{"project", "breakdown_version", "team" (the latest version: {id, version, breakdown_version, plan, from_ai, who, at}; null before any), "ai_version", "versions" [{version, from_ai, who, at}], "brands" [{brand, models, default, write, read, why}], "roles" [{uid, name, what, builtin, writer, reviewer}], "personas" [{uid, name}], "brains" [{uid, name}], "minors" [{id, name, deferred}]}`.

### `act dev_flow_team_propose`

`team_field dev_flow_team_propose.type`, `team_field dev_flow_team_propose.project`, `team_field dev_flow_team_propose.breakdown_version`, `team_field dev_flow_team_propose.seats` (1-20: `name`, `brand`, `model`, `role`, `persona`, `brain`, `minors`), `team_field dev_flow_team_propose.reviewer` (required), `team_field dev_flow_team_propose.idem_key`. The project's breaker only, by its seat token, a member of the talk's thread now (else 403 `not_breaker`; from the page 403 `breaker_only`). No adds. 200 `{"team"}`, `from_ai` true.

### `act dev_flow_team_edit`

`team_field dev_flow_team_edit.project`, `team_field dev_flow_team_edit.breakdown_version`, `team_field dev_flow_team_edit.seats`, `team_field dev_flow_team_edit.reviewer`, `team_field dev_flow_team_edit.adds` ({roles, personas, brains}: each at most 10 of {name (1-20 characters), what (0-80)}), `team_field dev_flow_team_edit.idem_key`. The built-in page only. The person's version. 200 `{"team"}`.

### `act dev_flow_team_restore`

`team_field dev_flow_team_restore.project`, `team_field dev_flow_team_restore.idem_key`. 還原 AI 的建議: a new version with the AI's latest plan (none: 409 `no_ai_team`; of an older breakdown: 409 `breakdown_changed`). 200 `{"team"}`.

## Events

On the main database's `/api/v1/events/stream`, aggregate type `dev_flow_project`, `aggregate_id` `dev-flow:project:<project id>`; `sequence` is the main database's next for that aggregate; `event_id` is `dev-flow:<table>:<row id>` (`projects`, `tickets`, `steps`, `item_sendbacks`, `drafts`, `draft_locks`, `point_puts`, `breakdowns`, `summary_rounds`, `summary_findings`, `summaries`, `team_plans`).

| Event | Payload |
|---|---|
| `dev_flow.project.created` | `{"project_id"}` |
| `dev_flow.ticket.filed` | `{"project_id", "item_id", "ticket_id", "kind", "at"}` (a verdict too, `kind` `verdict`) |
| `dev_flow.step.moved` | `{"project_id", "item_id", "step_id", "from", "to", "at"}` |
| `dev_flow.item.sent_back` | the person's 不對 (甲段其餘 §E): `{"project_id", "item_id", "ticket_id", "lines", "at"}`, `ticket_id` the verdict's, `lines` the numbers of 怎麼試 that failed; never what the person saw |
| `dev_flow.point.put` | a point written or its next rev (4.1, 18992 r1 L1): `{"project_id", "point_id", "rev", "at"}`; `event_id` `dev-flow:point_puts:<point id>:<rev>`. No word of the point: the page reads it with the route |
| `dev_flow.draft.made` | a draft made (4.1): `{"project_id", "draft_id", "version", "sha256", "at"}`; `event_id` `dev-flow:drafts:<draft id>` |
| `dev_flow.draft.locked` | a draft confirmed (4.1): `{"project_id", "draft_id", "version", "sha256", "at"}`; `event_id` `dev-flow:draft_locks:<draft id>` |
| `dev_flow.breakdown.made` | a breakdown written (5.1.1, 18992 r1 L2: one a breakdown, not one an item): `{"project_id", "breakdown_id", "version", "draft_version", "at"}`; `event_id` `dev-flow:breakdowns:<breakdown id>` |
| `dev_flow.summary.started` | a round started (5.2.1): `{"project_id", "round_id", "breakdown_version", "tree_rev", "brands", "at"}`; `event_id` `dev-flow:summary_rounds:<round id>` |
| `dev_flow.summary.heard` | a brand of a round named its seat or ended (5.2.1): `{"project_id", "round_id", "finding_id", "brand", "ended", "at"}`; never what it said |
| `dev_flow.summary.made` | a round's summary written (5.2.2): `{"project_id", "summary_id", "round_id", "headline", "at"}` |
| `dev_flow.team.planned` | a version of the team (5.2.4): `{"project_id", "plan_id", "version", "from_ai", "at"}` |
| `dev_flow.ask` | a task waiting to be called back after a crash: `{"project_id", "item_id", "span_id", "cell", "why": "call_back", "at"}`; `event_id` `dev-flow:call-back:<span id>`, once a wait. A task that waited 24 hours for disk space: `{"project_id", "item_id", "mark_id", "cell", "why": "resource_24h", "need_bytes", "free_bytes", "short_gb", "at"}` (`free_bytes`, `short_gb` null when the space could not be read); `event_id` `dev-flow:resource-ask:<mark id>`, once a wait. A line of 怎麼試 sent back a third time (3.1 §4): `{"project_id", "item_id", "ticket_id" (the review), "line", "times", "why": "sent_back_3", "at"}`; `event_id` `dev-flow:sent-back:<review id>` |

Ids, kinds, cells and times only: never a name or a ticket's text (read them with the routes above). Adding, editing, moving, putting aside and naming on items writes no event.

## The note to a seat back at its task

A seat revive brings back to a task after a stop on purpose, or one the person calls back after a crash, gets one note from aibd in AI Dev Flow's own voice: sender `system:flow` (`seat_send::FLOW_FROM`; not `system:next`, not `system:drive`, never a person's input), `sender_kind` `system`, not a work order, its send key `flow-back:<the wait span's id>` (one note a coming back). Its text is ids and the cell's code only: `你在 <item id> 任務的 <cell> 格,上一張單子是 <ticket id>` (no ticket yet: `你在 <item id> 任務的 <cell> 格,還沒有單子`).

The person's 不對 (甲段其餘 §E) gives the writer one note in the same voice, when that seat is there: send key `flow-sendback:<the verdict's id>` (one note a 不對). Its text is ids and line numbers only, never what the person saw (that stays in `dev-flow.sqlite` and on the page): `驗收不對,退回寫程式:<item id> 任務,完成單 <done ticket id>,怎麼試第 <n>、<n> 條沒過,退回單 <verdict id>`.

## The flow's notes on review (3.1 §4)

In the same voice (`system:flow`), ids and where to read only (R32): a done that asks review gives each reviewer of each task of the small item one note, send key `flow-review:<done id>:<seat>`: `請審 <item id> 任務的完成單 <done id>:在 GET /api/v1/dev-flow/items/<item id>/tickets 讀;審作者倉 refs/aibd/dev-flow/<done id>/done 那一顆，不讀寫的人資料夾;交重審單` (afb95 N1: the work reviewed is the head aibd kept under the ticket's ref, not the writer's folder, whose `.git` the seat can change). A reviewer not running gets it in its inbox; nobody is put in its place but by the person. At each start, once the call-backs are planned (`dev_flow_resume::at_start`), every task in `review_other` has the seats still waited for on its done (no review on that head yet) called again with the same key (7.1.2 6.6: aibd stopped between a done's write and its call lost the call); the key is sent once, so a seat already called is not called twice. A fail gives the writer one, send key `flow-sendback:<review id>`: `<item id> 任務退回到 code 格:第 <n、…> 條沒過,看重審單 <review id>;下一張領取單照這幾條`.
