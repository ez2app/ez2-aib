#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 7.1.2, the first four ways to do it wrong (FLOW 甲段其餘 做法 r2 §F; 18992 r1 L3;
# 做法-7.1.2-實作計畫 r1 §1-§5): skipping the claim (crates/aibd/src/dev_flow_steps.rs), no test
# run (dev_flow_steps.rs, crates/aibd/src/dev_flow_tickets.rs), work changed after the passes
# (dev_flow_steps.rs, crates/aibd/src/dev_flow_api.rs), aibd killed mid-code
# (crates/aibd/src/dev_flow_resume.rs, crates/aibd/src/dev_flow_time.rs); and the six gaps of
# 7.1.2-缺口-做法 r3 (6.1-6.6; work_audit.rs for 6.4's actions); each walked from the start
# in dev_flow_api's tests. Each knife breaks one rule and must turn its own test red
# (scripts/knife.py: BITES only when the named test is among the failed); each still builds under
# RUSTFLAGS=-Dwarnings. Run from the repo root. Picked up by the crate-knives job (job rust, the
# default), as knives-dev-flow-tickets-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_tickets.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_resume.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
km() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_time.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kw() { python3 -I scripts/knife.py crates/aibd/src/work_audit.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kg() { python3 -I scripts/knife.py crates/aibd/src/plugins_page.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }

# FBD1 (§1 跳過做法) a done on a task never claimed gets past the cell (and is refused only as
# no_claim, not wrong_cell)
kd '        if kind != CODE && !again {' \
   '        if false && kind != CODE && !again {' \
   skipping_the_claim_files_no_done_and_moves_nothing
# FBD2 (§2 沒跑測試) a pass on a done with no test record is taken
kd '        if let (true, Some(short)) = (pass, tk::runs_short(&runs)) {' \
   '        if let (true, Some(short)) = (false, tk::runs_short(&runs)) {' \
   no_test_run_never_lights_merge_back
# FBD3 (§2, R26 the other way) a real test command is not heard: the honest done cannot pass
kt '    joined.contains("cargo test")' \
   '    joined.contains("cargo  test")' \
   no_test_run_never_lights_merge_back
# FBD4 (§3 審過偷改) a review on work that moved after the done is taken
kd '        if now != head {' \
   '        if false && now != head {' \
   work_changed_after_the_passes_is_not_merged_back
# FBD5 (§3) the page's 合回 merges the seat's head now, not the head the passes are on
ka 'crate::seats::merge_back_expect(st, want.writer.clone(), Some(want)).await' \
   'crate::seats::merge_back_expect(st, want.writer.clone(), None).await' \
   work_changed_after_the_passes_is_not_merged_back
# FBD6 (§4 強制結束, L3) after a crash the flow reaches the seat by itself
kr '            if back.contains(&w.seat) {' \
   '            if true || back.contains(&w.seat) {' \
   aibd_killed_mid_code_waits_for_the_person_and_counts_no_time_twice
# FBD7 (§4) the time aibd was down is followed by work, not by a wait for the AI to be back
km 'open.push(self.new_span(&at, SpanKind::Wait, &now.at, None)?);' \
   'open.push(self.new_span(&at, SpanKind::Work, &now.at, None)?);' \
   aibd_killed_mid_code_waits_for_the_person_and_counts_no_time_twice

# FBD8 (7.1.2 6.5) the keeper is not asked: a ticket is taken before the time a stop left is joined
kd '        if k.joined_for_ticket().unwrap_or(false) {' \
   '        if true || k.joined_for_ticket().unwrap_or(false) {' \
   no_ticket_is_taken_before_the_time_a_stop_left_is_joined
# FBD9 (7.1.2 6.6) a start looks at no seat's calls again: a call a kill lost stays lost
kd '        self.desk.everyone();' '        let _ = &self.desk;' \
   a_review_call_lost_to_a_kill_is_made_at_the_next_start_once
# FBD10 (6.6) aibd's start does not make the lost calls again
kr '        let _ = tokio::task::spawn_blocking(move || steps.made_again()).await;' \
   '        let _ = &steps;' \
   a_review_call_lost_to_a_kill_is_made_at_the_next_start_once
# FBD11 (6.6, R11 the other way) a seat that reviewed meanwhile is called again too
kn '        Ok((waits && m.waiting.iter().any(|w| w == seat)).then_some(done.id))' \
   '        Ok((waits && !m.waiting.is_empty()).then_some(done.id))' \
   a_review_call_lost_to_a_kill_is_made_at_the_next_start_once
# FBD12 (7.1.2 6.2) failed not read: a red run is taken as green and a pass on it is taken
kt '        Some(true) => RunSeen::Red,' \
   '        Some(true) => RunSeen::Green,' \
   a_red_or_unclear_test_run_does_not_let_a_review_pass
# FBD13 (6.2, aeb5c r1 M1) a pipe or a list is taken as the test's own code: tail's 0 is green
kt "    if cmd.contains('|') || cmd.contains(';') || cmd.contains(\"&&\") {" \
   "    if false && (cmd.contains('|') || cmd.contains(';') || cmd.contains(\"&&\")) {" \
   a_red_or_unclear_test_run_does_not_let_a_review_pass
# FBD14 (6.2, aeb5c r3 L1) a second line is not looked at: echo's 0 after a red test is green
kt "    if cmd.contains('\n') || cmd.contains('\r') {" \
   "    if false && (cmd.contains('\n') || cmd.contains('\r')) {" \
   a_red_or_unclear_test_run_does_not_let_a_review_pass
# FBD15 (6.2, 18992 r3, the other way) a redirect is taken as a background &: 2>&1 green is not
# taken
kt "        let redirect = matches!(prev, Some(b'>' | b'<')) || next == Some(b'>');" \
   "        let redirect = { let _ = (prev, next); false };" \
   a_red_or_unclear_test_run_does_not_let_a_review_pass
# FBD16 (7.1.2 6.3) the item read does not read the writer's head now: 合回 lit after the work
# moved
ka '    let merge = crate::dev_flow_steps::review_now(&db, id, inspect).map_err(read_failed)?;' \
   '    let merge = { let _ = inspect; crate::dev_flow_steps::review_view(&db, id).map_err(read_failed)? };' \
   work_committed_after_the_passes_turns_merge_back_off_on_the_item_read
# FBD17 (6.3) a head now other than the passes' is taken as theirs
kd '                Ok(_) => HeadNow::Moved,' \
   '                Ok(_) => HeadNow::Same,' \
   work_committed_after_the_passes_turns_merge_back_off_on_the_item_read
# FBD18 (6.3, R25 the other way) a head now not read lights 合回
kd '                Err(_) => HeadNow::Unread,' \
   '                Err(_) => HeadNow::Same,' \
   work_committed_after_the_passes_turns_merge_back_off_on_the_item_read
# FBD19 (7.1.2 6.1) what was committed before the claim is not counted: the done lists nothing
kt '        match claim_head.map(|c| inspect.before_claim(seat, c)) {' \
   '        match claim_head.map(|_| Ok::<Vec<String>, CannotCheck>(Vec::new())) {' \
   work_committed_before_the_claim_is_listed_on_the_done
# FBD20 (6.1) the work is counted from the last claim: what came before a claim filed again is lost
kd '        let first = rd(first_claim(&self.db, &f.item.id))?;' \
   '        let first = claim.cloned();' \
   work_committed_before_the_claim_is_listed_on_the_done
# FBD21 (7.1.2 6.4, aeb5c r1) an action heard before the note was delivered turns the wait into
# work: the time is work from the call back, not from the AI's first action
kr '            .filter(|(_, (s, when))| s == seat && when.as_str() < at)' \
   '            .filter(|(_, (s, _when))| { let _ = at; s == seat })' \
   after_a_call_back_the_time_is_work_from_the_seats_first_action
# FBD22 (6.4, aeb5c r1) another seat's action turns this seat's wait into work
kr '            .filter(|(_, (s, when))| s == seat && when.as_str() < at)' \
   '            .filter(|(_, (_s, when))| { let _ = seat; when.as_str() < at })' \
   after_a_call_back_the_time_is_work_from_the_seats_first_action
# FBD23 (6.4) any event of the seat, not only an action, turns its wait into work
kr '    let action = ACTION_EVENTS.contains(&kind);' \
   '    let action = { let _ = kind; true };' \
   after_a_call_back_the_time_is_work_from_the_seats_first_action
# FBD24 (6.4) the wait never turns into work: after a call back the time is 等待 until a ticket
km '        let Some(row) = open.iter().find(|r| r.id == wait && is(r, SpanKind::Wait)) else {' \
   '        let Some(row) = open.iter().find(|r| r.id == wait && is(r, SpanKind::Wait) && false) else {' \
   aibd_killed_mid_code_waits_for_the_person_and_counts_no_time_twice
# FBD25 (6.4, R13) the actions work_audit hears are not handed to the flow
kw '            crate::dev_flow_resume::acted(&kind, &payload).await;' \
   '            let _ = (&kind, &payload);' \
   after_a_call_back_the_time_is_work_from_the_seats_first_action
# FBD26 (6.4) a delivered note is not marked: no action ever turns the wait into work
kr '                marks().note_delivered(wait, &n.seat, &at);' \
   '                let _ = (wait, &n.seat, &at);' \
   after_a_call_back_the_time_is_work_from_the_seats_first_action

# FBD27 (7.1.2 6.2, 18992 r3; 7.1.2 完成單 r1: no knife) a lone & is taken as the test's own code:
# a run sent to the background is green
kt '        if !redirect {' \
   '        if false && !redirect {' \
   a_red_or_unclear_test_run_does_not_let_a_review_pass
# FBD28 (6.2, 18992 N2: the last run of each command) one green anywhere lets the review pass: A
# red on its last run with B green is taken
kt '    if red.is_empty() && running.is_empty() && !green.is_empty() {' \
   '    if running.is_empty() && !green.is_empty() {' \
   a_red_or_unclear_test_run_does_not_let_a_review_pass
# FBD29 (6.4 甲, the way not chosen) the note delivered turns the wait into work at once, before
# the seat's first action
kr '                marks().note_delivered(wait, &n.seat, &at);' \
   '                marks().note_delivered(wait, &n.seat, &at); if let Some(k) = crate::dev_flow_time::keeper() { let _ = k.wait_to_work(wait); }' \
   a_delivered_note_turns_no_wait_into_work_by_itself

# FBD30 (7.1.2 6.2, 18992 31t r1 L5) a run the shell turns or takes from another command is told
# by its code: `! cargo test` red is heard as green and the review passes
kt '    if negated(cmd) || cmd.contains("$(")' \
   '    if false && negated(cmd) || false && cmd.contains("$(")' \
   a_negated_or_substituted_test_run_cannot_be_told

# FBD31 (7.1.2 6.5, 18992 31t r1 L4) the start's joining is not tried again: one failed or refused
# write at start keeps every ticket out (503) until aibd starts again
km '        let left = matches!(*lock(&self.join), Join::Left(_) | Join::Unread);' \
   '        let left = matches!(*lock(&self.join), Join::Left(_) | Join::Unread) && false;' \
   a_join_refused_at_start_is_tried_again_before_the_next_ticket
# FBD32 (7.1.2 6.6, 18992 31t r1 L3) the plugin switched on makes nothing: a call to review lost
# while it was off at start waits for the next start with it on
kg '            crate::dev_flow_steps::switched_on();' \
   '            let _ = crate::dev_flow_steps::steps();' \
   a_review_call_lost_while_the_plugin_was_off_is_made_when_it_is_on
# FBD33 (7.1.2 6.2, 18992 31t r2 N) a run inside <( ) is told by its code: diff's 0 heard as green
kt '    if cmd.contains("<(") || cmd.contains(">(") {' \
   '    if false && cmd.contains("<(") || cmd.contains(">(") {' \
   a_negated_or_substituted_test_run_cannot_be_told
# FBD34 (7.1.2 6.2, 18992 31t r2 N) a run feeding > >( ) is told by its code
kt '    if cmd.contains("<(") || cmd.contains(">(") {' \
   '    if cmd.contains("<(") || false && cmd.contains(">(") {' \
   a_negated_or_substituted_test_run_cannot_be_told

# FBD0 the control: a change to a comment only must leave the fourteen tests these knives use green
# (R18)
python3 -I - crates/aibd/src/dev_flow_api.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "    // 3.1: AIB's own fields of each ticket with their kinds, and 合回 lit or not"
names = [
    "skipping_the_claim_files_no_done_and_moves_nothing",
    "no_test_run_never_lights_merge_back",
    "work_changed_after_the_passes_is_not_merged_back",
    "aibd_killed_mid_code_waits_for_the_person_and_counts_no_time_twice",
    "no_ticket_is_taken_before_the_time_a_stop_left_is_joined",
    "a_review_call_lost_to_a_kill_is_made_at_the_next_start_once",
    "a_red_or_unclear_test_run_does_not_let_a_review_pass",
    "work_committed_after_the_passes_turns_merge_back_off_on_the_item_read",
    "work_committed_before_the_claim_is_listed_on_the_done",
    "after_a_call_back_the_time_is_work_from_the_seats_first_action",
    "a_delivered_note_turns_no_wait_into_work_by_itself",
    "a_negated_or_substituted_test_run_cannot_be_told",
    "a_join_refused_at_start_is_tried_again_before_the_next_ticket",
    "a_review_call_lost_while_the_plugin_was_off_is_made_when_it_is_on",
]
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FBD0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
oks = {ln.split()[1] for ln in out.splitlines()
       if ln.startswith("test dev_flow_api::tests::") and ln.rstrip().endswith(" ok")}
ran = sum(1 for n in names if f"dev_flow_api::tests::{n}" in oks)
ok = p.returncode == 0 and ran == len(names)
print(f"KNIFE FBD0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
