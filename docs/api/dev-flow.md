# AI Dev Flow API (`ai-dev-flow`, API 1)

FLOW 1.1 part 1 (做法 r2). The built-in plugin `ai-dev-flow`; the code is `crates/aibd/src/dev_flow.rs`.

This file is a contract: a route or act listed here must exist in aibd (`dev_flow::tests::every_route_and_act_in_the_doc_exists`). Entries are only added, never taken away or renamed.

## Who may call

- The two reads: a confirmed paired page or the start-up token (a seat's token is refused by the guard).
- The act: a confirmed page paired on the built-in page in this pairing only. A user folder page, a pairing carried over an update and a seat's token get 403 `page_only`.

## Answers every route and the act share

| Status | `code` | When |
|---|---|---|
| 409 | `plugin_off` | the plugin is switched off |
| 503 | `dev_flow_unavailable` | `<data>/dev-flow.sqlite` did not open at start; `message` is the reason (empty file, no version, damaged, written by a newer AIB) |

A refusal is `{code, message, request_id}`. `GET /api/v1/version` has `capabilities.ai_dev_flow = {"api": 1}` only while the plugin is on.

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

Body: `{"type": "dev_flow_project_create", "name": text, "idem_key": text}`; no other key (400 `unknown_field`).

- `name`: 1-200 characters, no space at either end, no control or direction character (400 `name`).
- `idem_key`: 1-64 printable ASCII characters (400 `idem_key`).
- 200 `{"project": project}`.
- The same caller with the same `idem_key` and the same body: the first answer again, nothing written. Another body: 409 `idem_conflict`.
- It writes the event `dev_flow.project.created` (aggregate `dev_flow_project`, the project's id, sequence 1, `event_id` `dev-flow:projects:<id>`, payload `{"project_id": id}`). The name is never in the event.
