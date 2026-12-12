#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 6.2.1-6.2.4, 小事 in the fast lane, 一鍵退回 with the whole thing kept first, the
# usage limit and 等你 (乙段 6.2 做法 r2; afb95 r1/r2, aeb5c r1/r2, 18992 r1/r2):
# crates/aibd/src/dev_flow_four.rs, crates/aibd/src/dev_flow_rollback.rs, the hooks of
# crates/aibd/src/dev_flow_steps.rs and crates/aibd/src/dev_flow_api.rs, the rules of
# crates/aib-store/src/flow.rs they answer with (dev-flow.sqlite version 15), keep_head's two new
# names in crates/aibd/src/seat_worktree.rs and the page apps/web/dist/dev-flow-four.js. Each knife
# breaks one protection and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); the DFF number in a test's comment is the test's. Run from the
# repo root. Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kq() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_four.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_four::tests::; }
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_rollback.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_rollback::tests::; }
kb() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_rollback.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kz() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_four::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_four::tests::; }
kj() { python3 -I scripts/knife.py apps/web/dist/dev-flow-four.js "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_four::tests::; }
kf() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_four::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kw() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_worktree::tests::; }
kA() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::a_running_rollback; }
kZ() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::a_running_rollback; }
kR() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_resource.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_resource::tests::room_again; }
kQ() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_four::tests::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib sent_trail::tests::; }

# ---- 6.2.1 小事 ----
# DFF1 (DFF1) a small task with no 怎麼試 is taken (as 400 how_to_test, not how_to_test_required)
kq '    if b.how_to_test.trim().is_empty() {' \
   '    if false && b.how_to_test.trim().is_empty() {' \
   a_small_task_says_how_it_is_tested_and_follows_the_fast_lane
# DFF2 (DFF1) a small task is made with no 快速通道 of its own
kq '        rulebook: Some(RULEBOOK_FAST.to_owned()),' \
   '        rulebook: None,' \
   a_small_task_says_how_it_is_tested_and_follows_the_fast_lane
# DFF3 (DFF2) a small task at the files limit is held
kq '        let files = self.files > SMALL_FILES_MAX;' \
   '        let files = self.files >= SMALL_FILES_MAX;' \
   a_small_task_grown_past_a_limit_waits_and_others_go_on
# DFF4 (DFF2) lines past the limit are not held
kq '        let lines = self.lines.is_some_and(|l| l > SMALL_LINES_MAX);' \
   '        let lines = self.lines.is_some_and(|l| l > SMALL_LINES_MAX * 100);' \
   a_small_task_grown_past_a_limit_waits_and_others_go_on
# DFF5 (DFF2, 先做不受影響的) a task that is not a small one in 快速通道 is held too
kq $'    if !db.is_small(&item.id)? || db.small_kept(&item.id)? {\n        return Ok(None);\n    }\n    let snap = db.snapshot()?;\n    let book = crate::dev_flow_rulebook::rulebook_of_item(&snap, &item.id);\n    if !book.is_some_and(|(b, _)| b == RULEBOOK_FAST) {' \
   $'    if db.small_kept(&item.id)? {\n        return Ok(None);\n    }\n    let snap = db.snapshot()?;\n    let book = crate::dev_flow_rulebook::rulebook_of_item(&snap, &item.id);\n    if book.is_none() {' \
   a_small_task_grown_past_a_limit_waits_and_others_go_on
# DFF6 (DFF3) 照小事繼續 is not remembered: asked again
kq '    if !db.is_small(&item.id)? || db.small_kept(&item.id)? {' \
   '    if !db.is_small(&item.id)? {' \
   keep_small_is_asked_once_and_old_words_are_asked_again
# DFF7 (DFF4) 轉一般流程 is taken while the task still follows 快速通道
kq '    if w.kind == WAIT_SMALL_GROWN && b.answer == SMALL_GENERAL && still_fast(&db, &w)? {' \
   '    if false && w.kind == WAIT_SMALL_GROWN && b.answer == SMALL_GENERAL && still_fast(&db, &w)? {' \
   general_is_taken_once_the_rulebook_is_general
# DFF8 (DFF4) an answer its kind does not take is written
kq '    if !answers_of(&w.kind).contains(&b.answer.as_str()) {' \
   '    if false && !answers_of(&w.kind).contains(&b.answer.as_str()) {' \
   general_is_taken_once_the_rulebook_is_general

# ---- 6.2.3 the usage limit ----
# DFF9 (DFF5) at the limit the next step is handed out
kq $'    if usage_at_limit(used, p.budget_milli) {\n        let content = json!({' \
   $'    if false && usage_at_limit(used, p.budget_milli) {\n        let content = json!({' \
   at_the_limit_the_next_step_waits_and_a_raised_limit_frees_it
# DFF10 (DFF5) the limit counts only past it, not at it
kf '    budget.is_some_and(|b| b > 0 && total >= b)' \
   '    budget.is_some_and(|b| b > 0 && total > b)' \
   at_the_limit_the_next_step_waits_and_a_raised_limit_frees_it
# DFF11 (DFF5) a raised limit leaves the steps it held waiting
kq '        if !v.open() || v.wait.kind != WAIT_USAGE_LIMIT {' \
   '        if v.open() || v.wait.kind != WAIT_USAGE_LIMIT {' \
   at_the_limit_the_next_step_waits_and_a_raised_limit_frees_it
# DFF12 (DFF-S3) the 80 % reminder comes again at every row past it
ks '                if latest_wait_in(&tx, &u.project, &key)?.is_none() {' \
   '                if true || latest_wait_in(&tx, &u.project, &key)?.is_none() {' \
   the_80_reminder_is_once_a_limit

# ---- 6.2.4 等你 ----
# DFF13 (DFF-S2, 內容變了重問) old words are answered
ks '    if w.content_sha256 != a.content_sha256 {' \
   '    if false && w.content_sha256 != a.content_sha256 {' \
   a_wait_is_answered_once_with_the_words_it_says_now
# DFF14 (DFF-S2) a question asked again is answered by its older row
ks '    if latest.map(|l| l.id) != Some(w.id.clone()) {' \
   '    if false && latest.map(|l| l.id) != Some(w.id.clone()) {' \
   a_wait_is_answered_once_with_the_words_it_says_now
# DFF15 (DFF6, R2 R13 等太久不算同意) a wait gets a clock
kq '    let after = db.add_usage(u, new_id(WAIT_ID_PREFIX)?)?;' \
   '    let _ = tokio::time::Duration::from_secs(1); let after = db.add_usage(u, new_id(WAIT_ID_PREFIX)?)?;' \
   a_wait_never_times_out
# DFF16 (DFF7, R24) a seat's token is let through to the four
kq '    FourAct::of(body).is_some()' \
   '    FourAct::of(body).is_some() && false' \
   every_act_of_the_four_is_the_pages
# DFF17 (DFF8) the page answers 等你 without the words it showed
kj 'content_sha256: w.content_sha256 })' \
   "content_sha256: '' })" \
   the_page_shows_the_four_from_the_routes_and_events
# DFF18 (DFF10) a move is not held by 等你
kz '            if !held && self.go(&f.item.id, &m)? {' \
   '            if (held || !held) && self.go(&f.item.id, &m)? {' \
   the_step_machine_asks_the_four_before_a_move

# ---- 6.2.2 一鍵退回: the lock ----
# DFF19 (afb95 L3, aeb5c M2) a ticket is taken while a rollback runs
kZ '        if rd(self.db.rollback_running(&f.item.project))?.is_some() {' \
   '        if false && rd(self.db.rollback_running(&f.item.project))?.is_some() {' \
   a_running_rollback_is_asked_by_every_way_in
# DFF20 (DFF10) merge back does not ask the lock
ka '    crate::dev_flow_four::not_rolling_back(&db, &b.item).map_err(Err)?;' \
   '    let _ = crate::dev_flow_four::not_rolling_back;' \
   the_step_machine_asks_the_four_before_a_move
# DFF21 (DFF9) the lock is never read
kq '    match db.rollback_running(&it.project).map_err(read_failed)? {' \
   '    match db.rollback_running(&it.project).map_err(read_failed)?.filter(|_| false) {' \
   a_running_rollback_holds_the_project
# DFF22 (DFF-S4, §2.8 11) two rollbacks of one project at once
ks '            if running_rollback_in(&tx, &r.project)?.is_some() {' \
   '            if false && running_rollback_in(&tx, &r.project)?.is_some() {' \
   a_rollback_locks_its_project_until_its_end

# ---- 6.2.2 一鍵退回: the list, the window, 留底, the undo, the checks ----
# DFF23 (DFF-R20, R24, aeb5c M2) a send with another list's SHA-256 or heads goes on
kr $'    if !guard_heads(&b, &l) {\n        let v = json!({' \
   $'    if false && !guard_heads(&b, &l) {\n        let v = json!({' \
   a_list_that_changed_rolls_nothing_back
# DFF24 (DFF-R19, §2.8 6, aeb5c M2) a window cancelled still rolls back
kr $'    if said != WindowSaid::Approved {\n        let (status, v) = window_end(' \
   $'    if false && said != WindowSaid::Approved {\n        let (status, v) = window_end(' \
   no_yes_of_the_owner_rolls_nothing_back
# DFF25 (DFF-R15, §2.8 7) the list's SHA-256 is blind to the head now
kr '            "c": self.c,' \
   '            "c": "",' \
   the_window_binds_the_list_and_its_heads
# DFF26 (DFF-R3, §2.8 3, aeb5c M1) tracked changes not committed are kept and rolled back over
kr $'    if !changed.is_empty() {\n        return Err(Halt::Dirty(changed));\n    }\n    safe(base)?;\n    let ls = [' \
   $'    if false && !changed.is_empty() {\n        return Err(Halt::Dirty(changed));\n    }\n    safe(base)?;\n    let ls = [' \
   tracked_changes_stop_it_and_nothing_is_made
# DFF27 (DFF-R4, §2.8 4) a conflict still makes R
kr '        0 if full_sha(&tree) => Ok(tree),' \
   '        0 | 1 if full_sha(&tree) => Ok(tree),' \
   a_conflict_makes_no_new_version
# DFF28 (DFF-R5, §2.8 5) a snapshot that failed still rolls back
kr $'        Err(h) => {\n            out.halt = Some(h);\n            return out;\n        }\n    };\n    out.snapshot = Some(snap.sha.clone());' \
   $'        Err(_) => Snap {\n            sha: String::new(),\n            prints: Vec::new(),\n            skipped: Vec::new(),\n        },\n    };\n    out.snapshot = Some(snap.sha.clone());' \
   a_snapshot_over_its_limit_rolls_nothing_back
# DFF29 (DFF-R5, afb95 L1) a file over 20 MiB is kept
kr $'    if m.len() > FILE_MAX {\n        return Err(Halt::Limit("file", rel.to_owned()));\n    }\n    let mut bytes = Vec::new();\n    f.take(FILE_MAX + 1)\n        .read_to_end(&mut bytes)\n        .map_err(|e| Halt::Unreadable(format!("{rel}: {e}")))?;\n    if bytes.len() as u64 > FILE_MAX {' \
   $'    if false && m.len() > FILE_MAX {\n        return Err(Halt::Limit("file", rel.to_owned()));\n    }\n    let mut bytes = Vec::new();\n    f.take(FILE_MAX + 1)\n        .read_to_end(&mut bytes)\n        .map_err(|e| Halt::Unreadable(format!("{rel}: {e}")))?;\n    if false && bytes.len() as u64 > FILE_MAX {' \
   a_snapshot_over_its_limit_rolls_nothing_back
# DFF30 (DFF-R1, afb95 N2) the temporary index is left in aibd's folder
kr '        let _ = std::fs::remove_file(&self.0);' \
   '        let _ = &self.0;' \
   a_rollback_is_one_new_commit_on_the_head_and_keeps_the_rest
# DFF31 (DFF-R7, 18992 L1) R is applied on a head that moved
kr '    if now != c {' \
   '    if false && now != c {' \
   the_checks_before_applying_stop_it
# DFF32 (DFF-R7, 18992 L1) R is applied over files changed since they were kept
kr '    if !moved.is_empty() {' \
   '    if false && !moved.is_empty() {' \
   the_checks_before_applying_stop_it
# DFF33 (DFF-R7, 18992 r2 L1) R is applied over an ignored file in its way
kr '    if !in_way.is_empty() {' \
   '    if false && !in_way.is_empty() {' \
   the_checks_before_applying_stop_it
# DFF33b (aeb5c on 1fadf591b L1) a changed file with a space or not in ASCII comes in quotes
kr $'        "-z",\n        "--no-renames",\n        "--untracked-files=no",' \
   $'        "--no-renames",\n        "--untracked-files=no",' \
   a_changed_file_is_named_as_it_is
# DFF34 (DFF-R17, §2.8 9, R34) git is given the folder's files to read, filters on
kr '    let hash = ["hash-object", "-w", "--no-filters", "--stdin"];' \
   '    let hash = ["hash-object", "-w", "--stdin"];' \
   the_rollback_runs_only_after_its_window_and_lock
# DFF35 (DFF-R10, §2.8 10, afb95 L1) a link is followed
kr '        let m = std::fs::symlink_metadata(&full)' \
   '        let m = std::fs::metadata(&full)' \
   a_link_is_kept_as_itself_and_never_followed
# DFF36 (DFF-R17, §2.8 1) R is applied by something other than a fast-forward
kr '        "--ff-only",' \
   '        "--ff",' \
   the_rollback_runs_only_after_its_window_and_lock
# DFF37 (DFF-R14, 18992 r2 L2) the commits are not AIB's
kr '    let name = format!("user.name={AIB_NAME}");' \
   '    let name = format!("user.name={AIB_NAME}x");' \
   aibds_git_reads_no_home_of_the_person
# DFF38 (DFF-R18, afb95 N2) a restore writes over a name met twice
kr '            .create_new(true)' \
   '            .create(true).truncate(true)' \
   a_name_met_twice_stops_the_restore

# ---- keep_head's two new names, both ways (18992 keep_head) ----
# DFF39 (§2.8 12) a snapshot's number is not checked
kw '            if !(1..=MADE_N_MAX).contains(n) || !lower_hex {' \
   '            if !(1..=u16::MAX).contains(n) || !lower_hex {' \
   a_made_head_is_kept_only_under_its_own_numbered_name
# DFF40 (sent_trail, afb95 N1) a kept head gets a name of its own
kt '            FlowHead::Snapshot { n, .. } => format!("snapshot/{n}"),' \
   '            FlowHead::Snapshot { n, .. } => format!("heads/snapshot-{n}"),' \
   the_kept_heads_have_their_own_names_and_are_never_pushed

# ---- R10: the wait that holds a move is its ticket's (one transaction) ----
# DFF41 (DFF-S6) the wait is committed before the rest of its ticket is checked: a ticket whose
# step moved leaves a wait behind
ks '                put_wait_in(&tx, w)?;' \
   $'                put_wait_in(&tx, w)?;\n                tx.commit()?;\n                return Ok(Wrote::New(row));' \
   a_wait_is_written_with_its_ticket_or_not_at_all
# DFF42 (DFF10) 變大就停 writes its wait at once, in a transaction of its own before the ticket's
kq '    let w = wait_row(item, WAIT_SMALL_GROWN, key, &content, Some(step), now)?;' \
   '    let w = put_wait(db, item, WAIT_SMALL_GROWN, key, &content, Some(step), now)?.0;' \
   the_step_machine_asks_the_four_before_a_move

# ---- aeb5c's and afb95's review of the code (12-12) ----
# DFF43 (DFF-S7, M1) a step is written while a rollback runs
ks '    if rolling_back_in(tx, &w.step.item)? {' \
   '    if false && rolling_back_in(tx, &w.step.item)? {' \
   no_step_moves_while_a_rollback_runs
# DFF44 (DFF-S8, M3) an answer is written though its step could not be
ks '                Some(false) => return Ok(Wrote::Refused(FlowRefused::StepMoved)),' \
   '                Some(false) => false,' \
   an_answer_is_written_with_the_step_it_moves_or_not_at_all
# DFF45 (DFF11, M3) no step machine: answered all the same, the task left where it was
kq $'        tracing::warn!(wait = %w.id, "dev-flow: no step machine, or a held step does not read");\n        return Err(step_not_read());' \
   $'        tracing::warn!(wait = %w.id, "dev-flow: no step machine, or a held step does not read");\n        return Ok(None);' \
   an_answer_moves_its_task_or_is_not_written
# DFF46 (DFF12, M1) the limit is raised while a rollback runs
kq '        .rollback_running(&b.project)' \
   '        .rollback_running("")' \
   nothing_moves_a_held_task_while_a_rollback_runs
# DFF47 (DFF13, L4) 轉一般流程 keeps the cell the fast lane named
kq '    let ready = if anew {' \
   '    let ready = if anew && w.id.is_empty() {' \
   general_goes_to_its_own_next_cell
# DFF48 (DFF-R22, afb95 N1) one yes runs the rollback again after it stopped
kr '        "n": n,' \
   '        "n": n.min(1),' \
   a_run_that_stopped_used_its_yes
# DFF49 (DFF-R21, M1) a seat's copy is merged into the folder while a rollback works in it
kr '        if on.is_none_or(|f| same_folder(&f, base) != Some(false)) {' \
   '        if on.is_none_or(|f| same_folder(&f, base) == Some(false)) {' \
   a_yes_rolls_back_once_and_holds_the_project_while_it_runs
# DFF50 (M1) 對 and 不對 are taken while a rollback runs
kA '    crate::dev_flow_four::not_rolling_back(&db, &item.id)?;' \
   '    let _ = crate::dev_flow_four::not_rolling_back(&db, &item.id);' \
   a_running_rollback_is_asked_by_every_way_in
# DFF51 (DFF-R23, M1) room again lets a held task go on while a rollback runs
kR '        if self.rolling_back(&m.item)? {' \
   '        if false && self.rolling_back(&m.item)? {' \
   room_again_under_a_rollback_moves_nothing
# DFF52 (DFF10, M1) 合回 of a seat's copy does not ask the rollback's folder
kQ '        tokio::task::spawn_blocking(move || crate::dev_flow_rollback::holds_merge(&store, &at));' \
   '        tokio::task::spawn_blocking(move || { let _ = crate::dev_flow_rollback::holds_merge; Ok::<bool, aib_store::StoreError>(store.seat_meta(&at.display().to_string()).is_err()) });' \
   the_step_machine_asks_the_four_before_a_move

# DFF53 (DFF-R24, aeb5c 6.2 L1) a rollback applied before aibd was cut is ended interrupted
kr '        let result = if made.is_some() {' \
   '        let result = if made.is_some() && r.n < 0 {' \
   a_run_cut_short_is_ended_as_the_folder_is
# DFF54 (DFF-R24, aeb5c 6.2 L1) R kept but never applied counts as applied
kr 'git_code(base, hooks, &within).is_ok_and(|(n, _)| n == 0)' \
   'git_code(base, hooks, &within).is_ok_and(|(n, _)| n >= 0)' \
   a_run_cut_short_is_ended_as_the_folder_is
# DFF55 (DFF-R25, aeb5c 6.2 L3) a task not merged back is listed to roll back
kr $'        Ok((1, _)) => {\n            return conflict(\n                "not_merged_back",' \
   $'        Ok((1, _)) if l.x.is_empty() => {\n            return conflict(\n                "not_merged_back",' \
   a_task_not_merged_back_is_not_rolled_back
# DFF56 (DFF-R18, aeb5c 6.2 N4) a restore that stopped leaves half of it
kr '    if done.is_err() {' \
   '    if done.is_err() && s.is_empty() {' \
   a_name_met_twice_stops_the_restore

# DFF57 (DFF-S4, afb95 int6 N3) the window's yes for one rollback is taken for the next
ks '            if r.nth.is_some_and(|shown| shown != n) {' \
   '            if r.nth.is_some_and(|shown| shown != n && n < 0) {' \
   a_rollback_locks_its_project_until_its_end
# DFF58 (DFF-S8, aeb5c int6 L2) a task put aside is answered and its step never made
ks $'    if aside_in(tx, &w.step.item)? {\n        return Ok(Some(false));' \
   $'    if aside_in(tx, &w.step.item)? {\n        return Ok(None);' \
   an_answer_is_written_with_the_step_it_moves_or_not_at_all
# DFF59 (DFF14, aeb5c int6 L3) one held step that does not read keeps the others held
kq $'            tracing::warn!(wait = %v.wait.id, "dev-flow: a step held at the limit stays held");\n            continue;' \
   $'            tracing::warn!(wait = %v.wait.id, "dev-flow: a step held at the limit stays held");\n            break;' \
   a_held_step_that_does_not_read_leaves_the_others_to_go_on
# DFF60 (DFF-R26) an executable or a link is kept as a plain file where the disk does not say it
kr '                "100755" => "100755",' \
   '                "100755" => "100644",' \
   the_index_says_the_mode_where_the_disk_does_not
# DFF61 (DFF-R27, afb95 int7 L2) the start reads the list again and ends a rollback just asked for
kr '    for r in left {' \
   '    for r in left.into_iter().chain(self::left(db)) {' \
   a_rollback_asked_after_the_start_is_not_ended
# DFF62 (aeb5c int7 L1) what waited for the lock is not looked at after the rollback's end
kr '    (cx.after_end)();' \
   '    let _ = cx.after_end;' \
   a_run_that_stopped_used_its_yes
# DFF63 (aeb5c int7 L1) nor after the start ended one a stop left
kr '    after();' \
   '    let _ = after;' \
   a_run_cut_short_is_ended_as_the_folder_is
# DFF64 (aeb5c int7 M1) with the plugin off the 補審 are walked and the reviewers called
kb '    if let (true, Some(s)) = (on, steps) {' \
   '    if let (_, Some(s)) = (on, steps) {' \
   a_backfill_asked_during_a_rollback_is_walked_after_it

# DFF0 the control: a change to a comment only must leave every test of the four green (R18)
python3 -I - crates/aibd/src/dev_flow_four.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The step a wait holds, as written."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DFF0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    runs = []
    for suite in ("dev_flow_four::tests::", "dev_flow_rollback::tests::"):
        runs.append(subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", suite],
                                   capture_output=True, text=True))
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = "".join(p.stdout + p.stderr for p in runs)
ran = sum(1 for ln in out.splitlines()
          if ln.startswith(("test dev_flow_four::tests::", "test dev_flow_rollback::tests::"))
          and ln.rstrip().endswith("ok"))
ok = all(p.returncode == 0 for p in runs) and ran >= 20
print(f"KNIFE DFF0 control: {'GREEN' if ok else 'RED'} rcs={[p.returncode for p in runs]} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
