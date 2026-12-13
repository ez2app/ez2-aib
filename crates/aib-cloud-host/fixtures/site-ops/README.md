# site-ops fixtures (f163c M1, 12-02)

The gate's and the root worker's own answers, byte for byte, with only the random parts pinned
(plan id / plan_sha256 = `11`×32, nonce = `22`×32, operation id = `20261201T130000Z-0123abcd`).

- written by: `site_operation_dispatch` tests (plan-*, apply-*, status-*) and
  `site_operation_worker` tests (result-*): a change in what the host prints turns those red
  until the file here changes too.
- read by: aibd `site_op_sign` tests (`parse_plan`) and `site_op_web` tests (`operation_of`,
  `status_body`), unchanged: the two ends cannot each stay green while not fitting each other.
- `sites-owner.txt`: the gate's owner `sites` answer (gate.rs `sites_can_archive` test; `mask <domain> unread` lines because the test writes no mask book (ebab8 20:43 第 3 項); live sites only, so no `golive` line: that one is only for an own domain's site waiting for DNS, gate.rs `sites_golive_waiting_only`), read
  by aibd `ez2_host::sites_of` (can_archive / can_remove).
- `status-remove-needs-recovery.txt` carries the `code` line since 6770f c7dc834d85.
- `result-remove-failed.txt` / `status-remove-failed.txt`: a refused remove (`not_archived`), the page's most common end (f163c L1).
- `plan-create-own.txt`: a custom domain create with `www_mode with_www` (6770f r0 1.2), TXT value
  pinned to `AbCdEf0123456789_-xyzQ`; aibd reads it through `ez2_host::clean` first.
- `plan-golive.txt` / `payload-golive.txt`: the gate's own go-live plan (dispatch golive test) and the bytes its proof checks (site_operation_proof test); aibd parses the plan through `ez2_host::clean` and signs exactly `payload-golive.txt` (08de5 r2: one shape both ends).
- `payload-push.txt` / `payload-push-undo.txt` (IFACE-site-push-host-aibd-001c4-1208 §2): the v2 bytes
  (`ez2-site-op-v2`, the action's parameter lines between the target and the plan id) the push plans
  sign, written by `site_operation_proof` tests (package hash pinned to `33`×32, push id to `44`×16);
  aibd's `site_op_sign` v2 signs exactly these (the gate moves first).
- `plan-push-undo.txt` (IFACE-site-push r1 §1): the gate's `site-plan push-undo` answer for the
  last push in `push-list.txt` (site_push_plan test; plan id `11`×32, nonce `22`×32 pinned as in
  `plan-push.txt`). `pushed_at` is the ledger's own time (`YYYYMMDDtHHMMSSz`).
- `push-list.txt`: root's push ledger as `site-push-list <code>` answers it (one line a push, oldest
  first, at most the last 20; state `applied` / `restored` / `undone` / `needs_recovery`); read by
  `site_push_plan::ledger_rows` and the gate route test.
- `result-push-succeeded.txt` / `result-push-undo-succeeded.txt`: root's result file for a v2 push
  (`check ok`; `check restored` has the same lines) and for its undo (`files_removed` = the files
  the push added, `files_put_back` = the old files it had replaced, `reload ok` / `not_ready`
  (a refused reload is said, not a failed undo; afb95 N1), `check undone`), written by the
  `site_push_run` worker tests (push id pinned to `44`×16). The lines after `check undone` are for a
  person on the host and the gate passes none of them on: `files_left` (the plugin's own files),
  `others_gone`, `home`, `active_before`, `active_after`; on a push `old_mixed yes` or `after_kept`.
  A failure is `failed` + `code`. An undo that is refused leaves the site as it is:
  `push_undo_changed_files`, `push_undo_folder_gone`, `push_undo_link`, `push_undo_not_kept`. Then a
  person looks (`needs_recovery` + `code`): `push_restore_failed` when the read-back does not match,
  `push_undo_site_broken` when the home page broke; `push-recheck` on the host ends it. A push may
  also answer `push_undo_unfinished`, `push_path_taken`, `push_old_changed`.
- `status-push-succeeded.txt` / `status-push-undo-succeeded.txt` (aeb5c #944 M, 18992): the gate's
  `site-op-status` answer for those two result files, written by `site_operation_dispatch`
  `answers_are_the_shared_fixtures_aibd_reads`. `status()` lets a push / push-undo result's own lines
  through (push_id, overwrite, active, files_*, reload, check), each in its grammar, for a push result
  only. aibd's `site_push` tests read these, never the result files: a line the gate drops turns
  both ends red.
- `payload-ssh-user-{add,extend,stop}.txt` / `plan-ssh-user-{add,extend,stop}.txt`: the v3 bytes an owner
  signs about a person let in by ssh (site_operation_proof test) and the gate's `site-plan` answer for the
  same values (signedplan test; plan id `11`×32, nonce `22`×32 pinned). `name` is unpadded base64url. The
  gate moves first, aibd follows.
- `payload-login-link.txt` / `plan-login-link.txt` (SPEC-site-login-card-39ac5-1211 r8, 001c4 12-12): the v3
  bytes of a signed login link and the gate's `site-plan login-link <code> <sha256> <login>` answer
  (plan id `11`×32, nonce `22`×32, hash `ab`×32, login `Ops.Admin@shop-1`). The `login` line comes
  after `token_sha256` (39ac5). Written by `site_operation_proof` tests
  (`login_link_payload_is_the_pinned_vector`) and `signedrun` tests (the answer's lines); aibd's
  `site_op_sign` payload_v3 signs exactly `payload-login-link.txt`.
- `login-admins.txt` (18992 12-12): the card entry's `login-admins` answer, written by
  `loginlink` tests; aibd `site_login` tests read it unchanged.
- `login-asks.txt` (18992 12-12, 5b560): the five lines one click of the login card sends, in their
  order: `sites`, the administrators, the plan, the proof, the operation asked about. aibd's
  `site_login` test makes each with the code the card runs; `cardcall` and `signedrun` tests read each
  with the code the host runs. The answers are `sites-owner.txt`, `login-admins.txt`,
  `plan-login-link.txt` (signed as `payload-login-link.txt`) and `status-login-link-succeeded.txt`
  (from `result-login-link-succeeded.txt`, root's own result). Neither end can change one alone.
