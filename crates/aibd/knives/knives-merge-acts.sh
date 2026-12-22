#!/usr/bin/env bash
# aib-knives: os=unix
# aibd §8 8b-3 (IFACE-merge r3): built-in page only, plan_sha verified against preview,
# a merged name loses the A13 format set and stays within NAME_MAX_CHARS; f163c REVIEW-macts
# M1 (window words), M2 (assignments as steps), L1 (stale plan), L2 (put back midway),
# L3 (the switch a seat had), N1 (a plan runs once), the journal numbered from 0, and on the
# undo side a put-back that fails is kept, not marked undone (da8e773f L1, N1).
# Every knife keeps each name it touches in use (a knife that leaves a name unused is a
# compile error, not a bite: receipt ae921-merge-acts-8b3-r2 line 66).
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
# ma-userpage
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if merge_from_user_page || page.carried {' \
  '            if (merge_from_user_page || page.carried) && false {' \
  --expect-fail merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo \
  -- cargo test -p aibd --locked --test merge_acts_owner merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo
# ma-plan
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    if computed != plan_sha {' \
  '    if computed != plan_sha && false {' \
  --expect-fail merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo \
  -- cargo test -p aibd --locked --test merge_acts_owner merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo
# ma-name
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    if trimmed.is_empty() || trimmed.chars().count() > NAME_MAX_CHARS {' \
  '    if trimmed.is_empty() || trimmed.chars().count() > NAME_MAX_CHARS * 1000 {' \
  --expect-fail merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo \
  -- cargo test -p aibd --locked --test merge_acts_owner merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo
# ma-fmt
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    let cleaned: String = s.chars().filter(|c| !format_char(*c)).collect();' \
  '    let cleaned: String = s.chars().filter(|c| !(format_char(*c) && false)).collect();' \
  --expect-fail merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo \
  -- cargo test -p aibd --locked --test merge_acts_owner merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo
# ma-seq
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '        let s = self.seq;' \
  '        let s = self.seq + 1;' \
  --expect-fail merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo \
  -- cargo test -p aibd --locked --test merge_acts_owner merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo
# ma-win-run
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '            resource: words, // M1 run' \
  '            resource: format!("{plan_sha}{}", &words[..0]), // M1 run' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ma-win-undo
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '            resource: words, // M1 undo' \
  '            resource: format!("{}{}", batch.batch_id, &words[..0]), // M1 undo' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ma-assign
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '        .filter(|r| merge_set.contains(r.role.as_str()))' \
  '        .filter(|r| merge_set.contains(r.role.as_str()) && false)' \
  --expect-fail merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo \
  -- cargo test -p aibd --locked --test merge_acts_owner merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo
# ma-assign-back
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '        role: old.to_string(),' \
  '        role: keep.to_string(),' \
  --expect-fail merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo \
  -- cargo test -p aibd --locked --test merge_acts_owner merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo
# ma-stale
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    if stale {' \
  '    if stale && false {' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ma-rollback
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '            let back = undo_steps(st, kind, &batch_id);' \
  '            let back = Ok::<(Vec<Value>, usize), ()>((Vec::new(), 0)).or_else(|()| undo_steps(st, kind, &batch_id));' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ma-before
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '                            &before["row"],' \
  '                            &before["none"],' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ma-once
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '                c.remove(plan_sha);' \
  '                c.remove(&plan_sha[..0]);' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ma-settle
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    if did && marked() {' \
  '    if did && marked() || true {' \
  --expect-fail 'merge_acts::tests::a_put_back_counts_only_when_the_store_took_it_and_the_journal_says_undone' \
  -- cargo test -p aibd --locked --lib 'merge_acts::tests::a_put_back_counts_only_when_the_store_took_it_and_the_journal_says_undone'
# ma-n1
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '            let (status, message) = if left != 0 {' \
  '            let (status, message) = if left != 0 || true {' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ma-archive-old (ebab8 11-25 14:44, c2f0b P2: the proxy trusts that a merged persona's old uid
# is archived as well as aliased; merge_notes_owner.rs asserts both after the run)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '                            kind: kind.to_string(),' \
  '                            kind: format!("{kind}-not-archived"),' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ma-undo-once (08de5 11-26 01:08 N: a second merge_undo is 409 and moves no step; the entry
# takes only done or partial_undo, the claim below stops a race; each has its own knife)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    matches!(state, "done" | "partial_undo")' \
  '    matches!(state, "done" | "partial_undo" | "undone")' \
  --expect-fail merge_acts::tests::an_undo_starts_from_a_done_batch_or_a_partial_undo_tried_again \
  -- cargo test -p aibd --locked --lib merge_acts::tests::an_undo_starts_from_a_done_batch_or_a_partial_undo_tried_again
# ma-undo-retry (ebab8 11-26 01:20: a partial_undo is undone again)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    matches!(state, "done" | "partial_undo")' \
  '    matches!(state, "done" | "partial_undo") && state != "partial_undo"' \
  --expect-fail merge_acts::tests::an_undo_starts_from_a_done_batch_or_a_partial_undo_tried_again \
  -- cargo test -p aibd --locked --lib merge_acts::tests::an_undo_starts_from_a_done_batch_or_a_partial_undo_tried_again
# ma-undo-list (the log offers undo only where merge_undo takes it)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '            let can_undo = undo_takes(&b.state) && b.keep_until.is_none_or(|k| now <= k);' \
  '            let can_undo = (undo_takes(&b.state) || true) && b.keep_until.is_none_or(|k| now <= k);' \
  --expect-fail merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo \
  -- cargo test -p aibd --locked --test merge_acts_owner merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo
# ap23-revoke (ebab8 11-25 15:26 AP23: a merged persona's always-allow rows are revoked, the
# kept persona's are not; merge_notes_owner.rs checks the ticket list after run and undo)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  'crate::net_allow::revoke_persona(&st.messages, old_uid, now)' \
  'crate::net_allow::revoke_persona(&st.messages, &old_uid[..0], now)' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ap23-preview (the preview says how many rows the merge ends)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  'always_allow_rows(&st2, &merged_uids(&resp["plan"]))' \
  'always_allow_rows(&st2, &merged_uids(&resp["plan"])[..0])' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ap23-window-run (the owner window of the run names the rows it ends)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  'match always_allow_rows(&st, &merged_uids(&plan))' \
  'match always_allow_rows(&st, &merged_uids(&plan)[..0])' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ap23-window-undo (the undo window says the revoked rows do not come back)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  'net_revoked_in(&st, &batch.batch_id)' \
  'net_revoked_in(&st, &batch.batch_id[..0])' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ap23-undo-step (undo closes the revoke step in the journal; it puts nothing back)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '"net_revoke" if state == StepState::Done => {' \
  '"net_revoke" if state == StepState::Done && false => {' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# ap23-words (window_text names how many rows end; a unit test, no daemon)
python3 -I scripts/knife.py crates/aibd/src/merge_plan.rs \
  '(n, false) => format!(",{n} 條一直允許失效"),' \
  '(n, false) => format!(",{n} 條"),' \
  --expect-fail the_window_says_how_many_always_allow_grants_end_and_that_undo_does_not_bring_them_back \
  -- cargo test -p aibd --locked --lib merge_plan::tests::the_window_says_how_many_always_allow_grants_end_and_that_undo_does_not_bring_them_back
# ma-undo-claim (the undo claims the batch as undoing before a step moves; without it the store
# refuses every step and the batch ends partial)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    match st.messages.merge_batch_state(&batch.batch_id, "undoing") {' \
  '    match st.messages.merge_batch(&batch.batch_id).map(|b| b.is_some()) {' \
  --expect-fail merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo \
  -- cargo test -p aibd --locked --test merge_acts_owner merge_acts_enforce_page_only_owner_gate_plan_sha_and_undo
# ma-undo-okfalse (c2f0b L1: Ok(false) is not undone)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    matches!(r, Ok(true))' \
  '    matches!(r, Ok(_))' \
  --expect-fail merge_acts::tests::a_step_counts_as_undone_only_when_the_journal_moved_it \
  -- cargo test -p aibd --locked --lib merge_acts::tests::a_step_counts_as_undone_only_when_the_journal_moved_it
# ma-undo-retry-mark (a failed write is marked retry)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '"why": "這一步還原時寫入失敗，沒有倒回", "retry": true}' \
  '"why": "這一步還原時寫入失敗，沒有倒回", "retry": false}' \
  --expect-fail merge_acts::tests::a_put_back_counts_only_when_the_store_took_it_and_the_journal_says_undone \
  -- cargo test -p aibd --locked --lib merge_acts::tests::a_put_back_counts_only_when_the_store_took_it_and_the_journal_says_undone
# ap23-partial (f163c L1 / c2f0b N1 on 9bfe2f1bc5: a revoke stopped partway still says how many
# rows it took)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '        before.saturating_sub(left.unwrap_or(0))' \
  '        before.saturating_sub(left.unwrap_or(before)) * 0' \
  --expect-fail merge_acts::tests::a_revoke_stopped_partway_still_counts_the_rows_it_took \
  -- cargo test -p aibd --locked --lib merge_acts::tests::a_revoke_stopped_partway_still_counts_the_rows_it_took
# ma-undo-leave (f163c L1 on abce51ed53: an undo stopped after its claim hands the batch back)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    matches!(db.merge_batch_state(batch_id, "partial_undo"), Ok(true))' \
  '    matches!(db.merge_batch_state(batch_id, "undoing"), Ok(true))' \
  --expect-fail merge_acts::tests::an_undo_that_stops_after_its_claim_hands_the_batch_back_for_another_try \
  -- cargo test -p aibd --locked --lib merge_acts::tests::an_undo_that_stops_after_its_claim_hands_the_batch_back_for_another_try
# ap23-code (ebab8 11-26 02:29: the answer gives a code and a count, the page writes the words)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  'v["net_allow"] = net_allow_part("revoked", n);' \
  'v["net_allow"] = net_allow_part("will_revoke", n);' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
# kind-kept (fc7f9 11-26 02:46: each kept entry has a kind the page writes in four languages)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '"kind": "write_failed", "why"' \
  '"kind": "changed_after", "why"' \
  --expect-fail merge_acts::tests::a_put_back_counts_only_when_the_store_took_it_and_the_journal_says_undone \
  -- cargo test -p aibd --locked --lib merge_acts::tests::a_put_back_counts_only_when_the_store_took_it_and_the_journal_says_undone
# kind-effect (the preview's effects carry a kind)
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '{"kind": "seat_next", "seat": code' \
  '{"kind": "rename", "seat": code' \
  --expect-fail mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run \
  -- cargo test -p aibd --locked --test merge_notes_owner mg13_mg14_brain_notes_copy_whole_undo_takes_back_and_a_placeholder_refuses_the_run
