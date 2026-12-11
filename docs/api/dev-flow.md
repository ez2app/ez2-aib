# AI Dev Flow API (`ai-dev-flow`, API 1)

FLOW 1.1 part 1 (做法 r2), 1.2 (做法 r3), 5.1.4, the tree by hand (甲段其餘 做法 r2 §A), 3.4.0, waiting for disk space (甲段其餘 做法 r2 §C), and 6.1, the person's acceptance with 不對 sent back to the writer (甲段其餘 做法 r2 §E). The built-in plugin `ai-dev-flow`; the code is `crates/aibd/src/dev_flow.rs` (projects), `crates/aibd/src/dev_flow_api.rs` (items, tickets, roles, the verdict) and `crates/aibd/src/dev_flow_resource.rs` (waiting for disk space).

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
| `act dev_flow_task_propose` | yes | 403 `page_only` |
| `act dev_flow_task_estimate` | 403 `seat_only` | only a seat named to write the small item the proposal is under; else 403 `not_assigned` |
| `act dev_flow_task_accept` | yes (the owner's window) | 403 `page_only` |

- A user folder page and a pairing carried over an update get 403 `page_only` on every act.
- A host seat's and a site seat's token are refused before this by their own closed lists (no `dev_flow_*` act on either).
- The seat is the token's: a `seat_id` in a body is not read.

## Answers every route and the act share

| Status | `code` | When |
|---|---|---|
| 409 | `plugin_off` | the plugin is switched off |
| 503 | `dev_flow_unavailable` | `<data>/dev-flow.sqlite` did not open at start; `message` is the reason (empty file, no version, damaged, written by a newer AIB) |

Going back to an older AIB (afb95 REVIEW 81e770d4f N2): `dev-flow.sqlite` is version 12 from 3.3.5 (`proposals`, `estimates`; 6 from 3.1, 5 from 甲段其餘 E; the number 12 is this branch's and is renumbered when the branches with 7-11 meet). Once an AIB of 3.3.5 opened it, an older AIB says `written by a newer AIB` and leaves the file as it is (aeb5c 3.3 r3 N1: a version swap's 退回 section says the plugin is not seen after going back). An AIB whose own version is lower does not open it and does not touch it (`written by a newer AIB`): every dev-flow route and act answers 503 `dev_flow_unavailable`, the rest of aibd runs; the projects, tickets and reviews come back as they were when the newer AIB runs again. A version swap's 退回 section says this; nobody lowers the file's version by hand.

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

### `GET /api/v1/dev-flow/projects/{id}/tree`

The left tree (3.3.1, 做法 r3 §1; `crates/aibd/src/dev_flow_board.rs`): `{"project": id, "tree_rev": number, "progress": {"done", "total"}, "rows": [row, ...], "proposals": [proposal, ...]}`, or 404 `not_found`. `rows` are the items of `GET /api/v1/dev-flow/projects/{id}/items` in the tree's order: each parent before what is under it, siblings by `ord`. A row is `{"id", "parent", "level", "ord", "name", "rev", "state", "dot", "progress"?, "cell"?, "ai"?}`:

- `state`: `cancelled` when it or an item above it is put aside (先不做), else `done` when the person accepted it (or, a small item, every task under it not put aside), else `running`: the tabs 執行中、完成、取消.
- `dot`: `done`, `working` (a span at work, or a step taken and no wait), `waiting` (any wait: `progress.state` `waiting`, `waiting_back`, `waiting_callback`, `interrupted`, `wait_resource`) or `idle` (nothing yet); a small item's is its tasks' (not put aside, not done) most waited: `waiting` over `working` over `idle`.
- `progress` (a small item only): its tasks under it not put aside, `done` of `total`. The answer's `progress` is the same for every task of the project.
- `cell` (a task with a step only): the cell of its last step.
- `ai` (an item with a seat named to write it only): `{"seat", "brand"}`; `brand` is the seat's provider when AIB 2.0 knows it, else null (the page writes 未知品牌 alone, never the seat id, R23).

`proposals` are the tasks proposed in the project, scheduled or not (`act dev_flow_task_propose`), each as that act answers it. Nothing is kept for this read: it is worked out at each read.

### `GET /api/v1/dev-flow/board`

Every project (3.3.6, 做法 r3 §2): `{"projects": [project, ...]}`, each as `GET /api/v1/dev-flow/projects` gives it with `{"tab", "station_now", "done", "total", "ai", "waiting", "waiting_total", "last_at"?}`:

- `tab`: `cancelled` (every small item put aside), `done` (every small item not put aside done), `waiting` (something waits for the person), else `running`.
- `station_now`: `done` when `tab` is done, `dev` once a step moved, else the project's `station`.
- `done`, `total`: its tasks (level 2 and under) not put aside, accepted of all.
- `ai`: `[{"seat", "brand"}, ...]`, the seats with a work span running on a task of the project now.
- `waiting`: `{"accept", "agree"}`: tasks in `lookback` with their reviews in (`review.lit`) and no verdict after their latest done (等驗收); proposals estimated and not scheduled (等同意). 等資源超過 30 分鐘 and 遇事不決 have no key until their code lands (no key, not 0). `waiting_total` is their sum.
- `last_at`: when a step of the project last moved; absent before any.

Ordered `waiting` first (the most waiting first), then `running`, `done`, `cancelled`, each by `last_at` (else `created_at`), the latest first. Nothing is kept for this read.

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

### `act dev_flow_task_propose` (3.3.5 加一個任務)

Fields: `field dev_flow_task_propose.type`, `field dev_flow_task_propose.parent` (a small item, level 1: a new proposal), `field dev_flow_task_propose.proposal` and `field dev_flow_task_propose.rev` (instead of `parent`: the proposal's words changed at the rev read), `field dev_flow_task_propose.name` (as an item's name), `field dev_flow_task_propose.how_to_test` (as an item's), `field dev_flow_task_propose.idem_key`. The page only.

- 200 `{"proposal": proposal}`: `{"id" (dfq_ and 16 hex digits), "rev", "project", "parent", "name", "how_to_test", "at", "estimated", "estimate"?, "item"?}`. `estimate` (`{"id", "proposal_rev", "minutes", "why", "who", "at"}`) is the latest one, there only when there is one; it counts (`estimated` true) only when its `proposal_rev` is `rev`. `item` is there once the proposal is accepted.
- Nothing goes into the items: a proposal is no task, and no seat claims it. A change of its words is a new `rev` (only added): an estimate of the old words no longer counts.
- The seat named to write the small item (the latest) gets one note in AI Dev Flow's own voice asking for an estimate of that rev (below). None named: no note; the page says nobody estimates yet.
- 409 `item_done`: the person accepted the small item already (its last verdict after its latest done ticket is 對, or every item under it is): add more from the discussion. 400 `not_small_item` (under a task); 404 `not_found` (no such item or proposal); 409 `revision_mismatch` with `expected_revision`; 409 `already_accepted`; 409 `already_skipped` (the small item is put aside); 400 `name`, `how_to_test`, `invalid_request` (`parent` and `proposal` both, or neither).

### `act dev_flow_task_estimate`

Fields: `field dev_flow_task_estimate.type`, `field dev_flow_task_estimate.proposal`, `field dev_flow_task_estimate.proposal_rev`, `field dev_flow_task_estimate.minutes` (1-10000; 400 `minutes`), `field dev_flow_task_estimate.why` (1-500 characters on one line; 400 `why`; an AI's words, shown as plain text), `field dev_flow_task_estimate.idem_key`. A seat's token only, the seat the token's: 403 `not_assigned` for a seat not named to write the small item; the page is 403 `seat_only`. 200 `{"estimate": estimate}`; 409 `revision_mismatch` with `expected_revision` (the words changed: estimate the new rev); 409 `already_accepted`.

### `act dev_flow_task_accept`

Fields: `field dev_flow_task_accept.type`, `field dev_flow_task_accept.proposal`, `field dev_flow_task_accept.rev`, `field dev_flow_task_accept.ticket` (the resend only), `field dev_flow_task_accept.idem_key`. The page only; no estimate, minutes or item from the page.

- Before any window: 409 `not_estimated` (no estimate of the words the proposal has now), `revision_mismatch` with `expected_revision`, `already_accepted`; 404 `not_found`.
- The owner's OS window only (owner check `dev_flow.task_accept`, category ProjectRuling, R24), as the verdict 對: 202 `{"done": false, "ticket", "reason": "owner_check_pending", "words", "object", "wait_event": "owner.answer"}`, kept nowhere; the same body with `ticket` after `owner.answer`. The window binds `{proposal, rev, estimate, minutes}`, made again by aibd on the resend: other words or a later estimate since is 409 `content_changed`, nothing written. The object is `排進新任務 · <minutes> 分鐘 · <the proposal's name>`. The window's own ends as the verdict's (403, none kept); no window on this machine: 403 `owner_check_unavailable`, nothing written.
- Approved: 200 `{"item": item}`: only now is the task written, under its small item, last of its siblings, `est_min` the estimate's minutes, its 怎麼試 lines numbered from 1; the project's `tree_rev` one more. From here it goes as any task (named to write, claimed, …). Accepted once: its item's id is the proposal's digits under `dfi_` (409 `already_accepted` after). The small item accepted or put aside since: 409 `item_done` / `already_skipped`, nothing written.

## Events

On the main database's `/api/v1/events/stream`, aggregate type `dev_flow_project`, `aggregate_id` `dev-flow:project:<project id>`; `sequence` is the main database's next for that aggregate; `event_id` is `dev-flow:<table>:<row id>` (`projects`, `tickets`, `steps`, `item_sendbacks`).

| Event | Payload |
|---|---|
| `dev_flow.project.created` | `{"project_id"}` |
| `dev_flow.ticket.filed` | `{"project_id", "item_id", "ticket_id", "kind", "at"}` (a verdict too, `kind` `verdict`) |
| `dev_flow.step.moved` | `{"project_id", "item_id", "step_id", "from", "to", "at"}` |
| `dev_flow.item.sent_back` | the person's 不對 (甲段其餘 §E): `{"project_id", "item_id", "ticket_id", "lines", "at"}`, `ticket_id` the verdict's, `lines` the numbers of 怎麼試 that failed; never what the person saw |
| `dev_flow.ask` | a task waiting to be called back after a crash: `{"project_id", "item_id", "span_id", "cell", "why": "call_back", "at"}`; `event_id` `dev-flow:call-back:<span id>`, once a wait. A task that waited 24 hours for disk space: `{"project_id", "item_id", "mark_id", "cell", "why": "resource_24h", "need_bytes", "free_bytes", "short_gb", "at"}` (`free_bytes`, `short_gb` null when the space could not be read); `event_id` `dev-flow:resource-ask:<mark id>`, once a wait. A line of 怎麼試 sent back a third time (3.1 §4): `{"project_id", "item_id", "ticket_id" (the review), "line", "times", "why": "sent_back_3", "at"}`; `event_id` `dev-flow:sent-back:<review id>` |

| `dev_flow.proposal.put` | a task proposed or its words changed (3.3.5; 18992 r1 L1): `{"project_id", "proposal_id", "rev", "at"}`; `event_id` `dev-flow:proposal-put:<proposal id>:<rev>` |
| `dev_flow.proposal.estimated` | the seat writing the small item estimated it: `{"project_id", "proposal_id", "rev", "estimate_id", "at"}`; `event_id` `dev-flow:proposal-estimated:<estimate id>`. The page reads the tree again on either and lights 同意 |

Ids, kinds, cells and times only: never a name or a ticket's text (read them with the routes above). Adding, editing, moving, putting aside and naming on items writes no event; a proposal's name, 怎麼試 and the AI's reason are never in its events.

## The note to a seat back at its task

A seat revive brings back to a task after a stop on purpose, or one the person calls back after a crash, gets one note from aibd in AI Dev Flow's own voice: sender `system:flow` (`seat_send::FLOW_FROM`; not `system:next`, not `system:drive`, never a person's input), `sender_kind` `system`, not a work order, its send key `flow-back:<the wait span's id>` (one note a coming back). Its text is ids and the cell's code only: `你在 <item id> 任務的 <cell> 格,上一張單子是 <ticket id>` (no ticket yet: `你在 <item id> 任務的 <cell> 格,還沒有單子`).

The person's 不對 (甲段其餘 §E) gives the writer one note in the same voice, when that seat is there: send key `flow-sendback:<the verdict's id>` (one note a 不對). Its text is ids and line numbers only, never what the person saw (that stays in `dev-flow.sqlite` and on the page): `驗收不對,退回寫程式:<item id> 任務,完成單 <done ticket id>,怎麼試第 <n>、<n> 條沒過,退回單 <verdict id>`.

A proposal (3.3.5) asks the seat named to write its small item for an estimate in the same voice, send key `flow-estimate:<proposal id>:<rev>` (one note a rev): `請估時間:小項目 <item id> 加了一個任務(提案 <proposal id> 第 <rev> 版)。` then `名稱:<name>`, `怎麼試:` and its lines numbered, then `估好用 dev_flow_task_estimate 回 proposal <id>、proposal_rev <rev>、minutes、why`. The name and 怎麼試 are the person's words for the AI, as a step's 怎麼試 lines are; never another seat's.

## The flow's notes on review (3.1 §4)

In the same voice (`system:flow`), ids and where to read only (R32): a done that asks review gives each reviewer of each task of the small item one note, send key `flow-review:<done id>:<seat>`: `請審 <item id> 任務的完成單 <done id>:在 GET /api/v1/dev-flow/items/<item id>/tickets 讀;審作者倉 refs/aibd/dev-flow/<done id>/done 那一顆，不讀寫的人資料夾;交重審單` (afb95 N1: the work reviewed is the head aibd kept under the ticket's ref, not the writer's folder, whose `.git` the seat can change). A reviewer not running gets it in its inbox; nobody is put in its place but by the person. At each start, once the call-backs are planned (`dev_flow_resume::at_start`), every task in `review_other` has the seats still waited for on its done (no review on that head yet) called again with the same key (7.1.2 6.6: aibd stopped between a done's write and its call lost the call); the key is sent once, so a seat already called is not called twice. A fail gives the writer one, send key `flow-sendback:<review id>`: `<item id> 任務退回到 code 格:第 <n、…> 條沒過,看重審單 <review id>;下一張領取單照這幾條`.
