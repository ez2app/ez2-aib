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

- A user folder page and a pairing carried over an update get 403 `page_only` on every act.
- A host seat's and a site seat's token are refused before this by their own closed lists (no `dev_flow_*` act on either).
- The seat is the token's: a `seat_id` in a body is not read.

## Answers every route and the act share

| Status | `code` | When |
|---|---|---|
| 409 | `plugin_off` | the plugin is switched off |
| 503 | `dev_flow_unavailable` | `<data>/dev-flow.sqlite` did not open at start; `message` is the reason (empty file, no version, damaged, written by a newer AIB) |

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

## A role

`{id, item, role, seat, active, set_by, at}`: `role` is `write` or `review`; rows are only added. The seats in a role are each seat's last row in it, when that row is `active`. Several seats may review one item.

## Routes past a project

### `GET /api/v1/dev-flow/projects/{id}/items`

`{"project": id, "tree_rev": number, "items": [item, ...]}`: every item of the project with its `tests`, by level, then parent, then `ord`, read at the same moment as `tree_rev` (send that `tree_rev` with a move). 404 `not_found` for no such project.

### `GET /api/v1/dev-flow/items/{id}`

`{"item": item, "cell": text or null, "ruleset": text, "tickets": [the last 20 tickets], "roles": {"write": [seat, ...], "review": [seat, ...]}, "progress": progress, "sent_back": sent_back or null}`, or 404 `not_found`.

`sent_back` (甲段其餘 §E) is the item's last 不對, null when it has none: `{"ticket", "item", "done_ticket", "lines", "saw", "writer", "writer_name", "told", "at", "open"}`. `ticket` is the verdict's id; `lines` the numbers of 怎麼試 that failed; `saw` what the person saw (the person's words: the page shows them as plain text); `writer` the seat it went back to (the latest named to write; null when none was) and `writer_name` that seat's name then; `told` whether that seat was there (open, not archived) and was given the note below; `open` whether its done ticket is still the item's latest (a new done ticket answers it). `told` false: the page says 等 <writer_name> 回來; another writer is the person's own `dev_flow_item_assign`.

`progress` (甲段其餘 做法 r2 §B, 3.2.1 / 3.2.2; `crates/aibd/src/dev_flow_resume.rs`) is what the task does now and the time it took, from its step moves and the spans of its run `task:<id>`:

| Field | Type | |
|---|---|---|
| `cell` | text or null | the cell of its last step move; before any, the cell of its running span; null when neither |
| `state` | text | `idle` (no span running), `working`, `waiting`, `waiting_back` (after a stop, the AI is on its way back), `waiting_callback` (after a crash: 中斷,等你叫回; only the person calls it back), `interrupted` (the plugin is off), `wait_resource` (等資源: held before a step for want of disk space), `waiting_you` (等你按: it waited 24 hours for space; only the person's 「再看一次」 looks again), `unknown` (a span kind a newer AIB wrote) |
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

Fields: `field dev_flow_ticket_file.type`, `field dev_flow_ticket_file.item`, `field dev_flow_ticket_file.kind` (`claim`, `done` or `review`), `field dev_flow_ticket_file.body` (1-16384 bytes), `field dev_flow_ticket_file.need_gb` (optional, a claim only: the disk space the task needs, in GB (10^9 bytes), at least 0.1 and at most 100000; 400 `need_gb` otherwise; kept with the claim, the last claim's counts; the seat's own estimate, which a later claim may lower: a hint that holds a step for space, not a floor the seat cannot get under), `field dev_flow_ticket_file.idem_key`. 200 `{"ticket": ticket}`; 403 `not_assigned`; 409 `no_done_ticket` (a review with no done ticket), `reviewer_is_author` (a review by the seat that filed the latest done ticket: seat ids are compared, which keeps code and flow from mistakes and is no guard against an AI).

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
  - The task goes back to 寫程式: aibd asks the step move for it (the same seam waiting for disk space hands a held step to; until the step machine of 3.1 is in, it is only logged and the row is what 3.1 reads). The writer is the seat named to write most lately.
  - That seat there (open, not archived): one note in AI Dev Flow's own voice (below). Not there, or none named: no note, `told` false.
- `ok`: the owner's OS window only (owner check `dev_flow.accept`, category ProjectRuling). The first send is 202 `{"done": false, "ticket", "reason": "owner_check_pending", "sha8", "words", "object", "wait_event": "owner.answer"}` and is kept nowhere. The page waits for the `owner.answer` event on `/api/v1/events/stream` (no polling) and sends the same body with `ticket`; the key's hash leaves `ticket` out, so it is the same request. Then 200 `{"ticket": verdict}`, once.
- The window binds `{item, verdict: "ok", done_ticket, done_ticket_sha256}`, the latest done ticket's id and whole SHA-256, made again by aibd on the resend: a done ticket filed in between (the same text too) is 409 `content_changed`, nothing written; pressed again, the window shows the new one. The window's object is `驗收通過 · 完成單 <first 8 of the hash> · <project · item>`: aibd's words and the 8 characters first, the names cleaned and cut to 40 characters after them. The ticket's text is never in the window.
- The window's own ends: 403 with owner_ok's word (`pair_touch_busy`, `pair_touch_cooling`, `pair_touch_limited`, `owner_check_unavailable`), 403 `denied`, 403 `expired`; none is kept under the key.
- No window on this machine (Linux has none; the owner check's switch off): 403 `owner_check_unavailable`, nothing changes. On Linux the verdict `ok` cannot be given.

## Events

On the main database's `/api/v1/events/stream`, aggregate type `dev_flow_project`, `aggregate_id` `dev-flow:project:<project id>`; `sequence` is the main database's next for that aggregate; `event_id` is `dev-flow:<table>:<row id>` (`projects`, `tickets`, `steps`, `item_sendbacks`).

| Event | Payload |
|---|---|
| `dev_flow.project.created` | `{"project_id"}` |
| `dev_flow.ticket.filed` | `{"project_id", "item_id", "ticket_id", "kind", "at"}` (a verdict too, `kind` `verdict`) |
| `dev_flow.step.moved` | `{"project_id", "item_id", "step_id", "from", "to", "at"}` |
| `dev_flow.item.sent_back` | the person's 不對 (甲段其餘 §E): `{"project_id", "item_id", "ticket_id", "lines", "at"}`, `ticket_id` the verdict's, `lines` the numbers of 怎麼試 that failed; never what the person saw |
| `dev_flow.ask` | a task waiting to be called back after a crash: `{"project_id", "item_id", "span_id", "cell", "why": "call_back", "at"}`; `event_id` `dev-flow:call-back:<span id>`, once a wait. A task that waited 24 hours for disk space: `{"project_id", "item_id", "mark_id", "cell", "why": "resource_24h", "need_bytes", "free_bytes", "short_gb", "at"}` (`free_bytes`, `short_gb` null when the space could not be read); `event_id` `dev-flow:resource-ask:<mark id>`, once a wait |

Ids, kinds, cells and times only: never a name or a ticket's text (read them with the routes above). Adding, editing, moving, putting aside and naming on items writes no event.

## The note to a seat back at its task

A seat revive brings back to a task after a stop on purpose, or one the person calls back after a crash, gets one note from aibd in AI Dev Flow's own voice: sender `system:flow` (`seat_send::FLOW_FROM`; not `system:next`, not `system:drive`, never a person's input), `sender_kind` `system`, not a work order, its send key `flow-back:<the wait span's id>` (one note a coming back). Its text is ids and the cell's code only: `你在 <item id> 任務的 <cell> 格,上一張單子是 <ticket id>` (no ticket yet: `你在 <item id> 任務的 <cell> 格,還沒有單子`).

The person's 不對 (甲段其餘 §E) gives the writer one note in the same voice, when that seat is there: send key `flow-sendback:<the verdict's id>` (one note a 不對). Its text is ids and line numbers only, never what the person saw (that stays in `dev-flow.sqlite` and on the page): `驗收不對,退回寫程式:<item id> 任務,完成單 <done ticket id>,怎麼試第 <n>、<n> 條沒過,退回單 <verdict id>`.
