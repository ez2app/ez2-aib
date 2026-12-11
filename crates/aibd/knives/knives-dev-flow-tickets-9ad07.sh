#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.1, the three tickets and the step machine (FLOW 3.1 做法 r3 §7; 18992 r1/r2, aeb5c
# r1/r2; 2.2 r3 §2): a ticket is its form, AIB fills in what it checks itself and decides each
# field's kind (crates/aibd/src/dev_flow_tickets.rs); a step moves only on a complete ticket, a
# fail sends the task back, the reviews light 合回 on the current head only, with the review list
# read when it is lit (crates/aibd/src/dev_flow_steps.rs); 合回 is the page's, with that head
# expected (crates/aibd/src/dev_flow_api.rs). Each knife breaks one rule and must turn its own test
# red (scripts/knife.py: BITES only when the named test is among the failed); each still builds
# under RUSTFLAGS=-Dwarnings. Run from the repo root. Picked up by the crate-knives job (job rust,
# the default), as knives-dev-flow-team-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_tickets.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kf() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_tickets.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_tickets::tests::; }

# FTK1 (§7 2) a seat claims a second task before it handed in the first
kd '        if !open.is_empty() {' \
   '        if !open.is_empty() && false {' \
   a_claim_blank_or_before_the_last_task_is_handed_in_is_refused
# FTK2 (§7 8, R25) a field AIB could not check is filed anyway
kd '    if cannot.is_empty() {' \
   '    if cannot.is_empty() || true {' \
   a_head_aib_cannot_read_files_no_ticket
# FTK3 (§7 4) a pass on a done with no test record is taken
kd '        if let (true, Some(short)) = (pass, tk::runs_short(&runs)) {' \
   '        if let (true, Some(short)) = (pass && false, tk::runs_short(&runs)) {' \
   a_done_says_what_its_work_brings_and_without_a_test_record_cannot_pass
# FTK4 (§7 5) a review on a head that moved after the done is taken
kd '        if now != head {' \
   '        if now != head && false {' \
   a_review_after_the_work_moved_is_refused_until_it_is_handed_in_again
# FTK5 (§7 6) a fail does not send the task back
kd '            let mv = Move::to_next(&from, &kind, fixed_next(w, CODE), &writer);' \
   '            let mv = Move::to_next(&from, &kind, fixed_next(w, LOOKBACK), &writer);' \
   a_fail_sends_the_task_back_with_its_lines_and_the_third_time_asks
# FTK6 (§7 6) the person is asked the first time a line is sent back, not the third
kd '            .filter(|(n, t)| lines.contains(n) && *t >= SENT_BACK_ASK)' \
   '            .filter(|(n, t)| lines.contains(n) && *t >= SENT_BACK_ASK - 2)' \
   a_fail_sends_the_task_back_with_its_lines_and_the_third_time_asks
# FTK7 (§7 7 aeb5c M1 (a), (c)) one seat's passes each count: 不同席 taken away
kd '        last.retain(|(s, _)| *s != seat);' \
   '        last.retain(|(s, _)| *s != seat || true);' \
   merge_lights_on_two_seats_passes_and_one_seat_counts_once
# FTK8 (§7 7 aeb5c M1 (b), r2 L1) a pass counts whether its seat is in the review list now or not
kd '        .filter(|s| reviewers.contains(s))' \
   '        .filter(|s| reviewers.contains(s) || true)' \
   merge_reads_the_review_list_as_it_is_now
# FTK9 (§7 7 aeb5c L1) passes counted by seat, not on the current head
kd '        if c.head.as_deref() != Some(head.as_str()) {' \
   '        if c.head.as_deref() != Some(head.as_str()) && false {' \
   passes_count_on_the_current_head_and_merge_expects_it
# FTK10 (2.2 r3 §2) every done asks review at once: the small item is not reviewed as one
kd '        .all(|o| o.kind.as_deref().is_some_and(|k| UNIT_HANDED.contains(&k)))' \
   '        .all(|o| o.kind.as_deref().is_some_and(|k| UNIT_HANDED.contains(&k)) || true)' \
   a_small_item_is_reviewed_once_its_last_task_hands_in

# FTK11 (§7 9, R29) a form with AIB's own field in it is read as another shape, not refused as one
kt '        if e.to_string().starts_with("unknown field") {' \
   '        if false && e.to_string().starts_with("unknown field") {' \
   a_form_with_aibs_own_field_in_it_is_not_taken
# FTK12 (§7 3, R26 one way) 範圍外 lists nothing
kt '            let out: Vec<&String> = names.iter().filter(|p| !in_scope(p, claim_files)).collect();' \
   '            let out: Vec<&String> = names.iter().filter(|p| !in_scope(p, claim_files) && false).collect();' \
   a_done_says_what_its_work_brings_and_without_a_test_record_cannot_pass
# FTK13 (§7 3, R26 the other way) 範圍外 blocks the done instead of marking it (只標紅不擋)
kt '            f.put("out_of_scope", checked(json!(out)));' \
   '            f.put("out_of_scope", if out.is_empty() { checked(json!(out)) } else { cannot(&CannotCheck::BadName) });' \
   a_done_says_what_its_work_brings_and_without_a_test_record_cannot_pass
# FTK14 (§7 3) a Rust file with mod tests in it is not a test file
kt '            && p.ends_with(".rs")' \
   '            && p.ends_with(".rs-not")' \
   a_done_says_what_its_work_brings_and_without_a_test_record_cannot_pass
# FTK15 (§7 4, 18992 L2) a test command with a space too many is not heard
kt '    joined.contains("cargo test")' \
   '    cmd.contains("cargo test")' \
   a_done_says_what_its_work_brings_and_without_a_test_record_cannot_pass

# FTK16 (§7 7 aeb5c L2) 合回 expects an older head than the one the passes are on
ka '    let want = state.head.clone();' \
   '    let want = db.checks_of(&b.item).ok().and_then(|c| c.into_iter().find(|c| c.head.is_some())).and_then(|c| c.head);' \
   passes_count_on_the_current_head_and_merge_expects_it
# FTK17 (規格 8) a seat's token merges its own work
ka '        FlowAct::MergeBack => WhoMay::PageOnly,' \
   '        FlowAct::MergeBack => WhoMay::PageAndSeat,' \
   passes_count_on_the_current_head_and_merge_expects_it
# FTK18 (afb95 REVIEW 81e770d4f L1) a tag character, a bidi control or a zero width the writing AI
# hid in its done ticket is taken, for the reviewing AI to read
kf '    if s.chars().any(unseen) {' \
   '    if s.chars().any(unseen) && false {' \
   a_ticket_with_a_character_nobody_sees_is_not_the_form

# FTK0 the control: a change to a comment only must leave every test these knives use green (R18)
python3 -I - crates/aibd/src/dev_flow_steps.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// §5: 合回 lit or not for `item` at this moment, with `vote` counted as filed."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FTK0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow_api::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 40
print(f"KNIFE FTK0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
