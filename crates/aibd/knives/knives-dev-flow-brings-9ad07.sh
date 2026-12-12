#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.4.5 B, 合回 merges only what was passed (做法 r8 §1; afb95 2de0bc92223ea8ad,
# 20ee79eb206bd8ad; 18992): whose a commit can be (crates/aibd/src/dev_flow_brings.rs), the marks
# of the seats (crates/aib-store/src/flow/marks.rs) and what is asked of the file while the folder
# is held. Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only
# when the named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from
# the repo root. Picked up by the crate-knives job (job rust, the default), as
# knives-dev-flow-misdo-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kb() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_brings.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_brings::tests::; }
kf() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_brings.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::what_was_said; }
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_rollback.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_rollback::tests::; }
km() { python3 -I scripts/knife.py crates/aib-store/src/flow/marks.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::marks::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow/marks.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::what_was_said; }

# FBR1 (afb95 M1) a task passed on a head that is not brought counts as passed
kb 'Ok(passed(item)?.filter(there))' \
   'Ok(passed(item)?.filter(|h| there(h) || true))' \
   a_task_passed_on_a_head_not_brought_is_not_passed

# FBR2 (18992 M1) a segment is of the task handed in at its end only
kb 'h.now.union(&h.since).cloned().collect()' \
   'h.since.clone()' \
   a_segment_is_of_every_task_in_hand

# FBR3 (afb95 r8 L1) a send-back is not read
kb '    for m in marks {' \
   '    for m in marks.iter().filter(|m| m.of != MarkOf::Back) {' \
   a_task_sent_back_in_the_middle_counts

# FBR4 (afb95 r8 L2) only the writer's own segments count
kb '    let segments = segments(marks);' \
   $'    let mut segments = segments(marks);\n    segments.retain(|s| s.seat == writer);' \
   another_seats_work_taken_in_is_held_to_its_task

# FBR5 (afb95 N1) rewritten work is taken for the next task
kb '            moved = g.fresh(from)' \
   '            moved = false && g.fresh(from)' \
   rewritten_work_and_work_of_no_task_are_not_merged

# FBR6 (afb95 L1) what a seat made with no task in hand is not said
kb '        } else if s.items.is_empty() {' \
   '        } else if false && s.items.is_empty() {' \
   rewritten_work_and_work_of_no_task_are_not_merged

# FBR7 said, and let through
kb 'self.items.is_empty() && self.nobody.is_empty() && self.rewritten.is_empty()' \
   'self.items.is_empty()' \
   rewritten_work_and_work_of_no_task_are_not_merged

# FBR8 (afb95 e7b362852c646b50 M1) a task passed speaks for commits not under its head
kb 'mine.iter().copied().filter(|c| !seen.contains(c))' \
   'mine.iter().copied().filter(|c| h.is_none() && !seen.contains(c))' \
   a_task_passed_speaks_for_the_commits_under_its_head_alone

# FBR9 (L1) amended work goes though another task of the seat is not passed
kb 'left.filter(|c| !all || !seen.contains(c))' \
   'left.filter(|c| (false && !all) || !seen.contains(c))' \
   amended_work_is_merged_once_every_task_of_the_seat_is_passed

# FBR10 (L1) what was there before the claim counts as shown
kb 'shown.contains(c) && !had.contains(c)' \
   'shown.contains(c) && (true || !had.contains(c))' \
   amended_work_is_merged_once_every_task_of_the_seat_is_passed

# FBR11 (afb95 N4) a rollback does not wait for the folder
kr '    let _one = lock.lock().unwrap_or_else(|e| e.into_inner());' \
   '    let _ = lock.lock().is_ok(); // knife: let go at once' \
   a_rollback_waits_for_the_folder_before_it_reads_its_head

# FBR12 (afb95 L2) the writer's mark git does not have, at a segment's start
kb '            if !g.known(from) && s.seat == writer {' \
   '            if false && !g.known(from) && s.seat == writer {' \
   work_no_mark_holds_is_listed_and_an_unread_mark_is_an_error

# FBR13 and at its end
kb '            if s.seat == writer {' \
   '            if false && s.seat == writer {' \
   work_no_mark_holds_is_listed_and_an_unread_mark_is_an_error

# FBR14 what was there before the flow is not listed
kb '.filter(|c| !placed.contains(*c))' \
   '.filter(|c| false && !placed.contains(*c))' \
   work_no_mark_holds_is_listed_and_an_unread_mark_is_an_error

# FBR15 a task given to another seat stays in the hand of the one before
kb '        if !self.now.remove(item) {' \
   '        if true || !self.now.remove(item) {' \
   a_mark_with_no_head_and_a_task_given_away

# FBR16 (afb95 2) another done than the one pressed, or a 不對 since
kf '    if !(m.lit && same) {' \
   '    if false && !(m.lit && same) {' \
   what_was_said_since_the_press_stops_the_merge

# FBR17 the done pressed is not compared
kf '    if !(m.lit && same) {' \
   $'    let _ = same;\n    if !m.lit {' \
   what_was_said_since_the_press_stops_the_merge

# FBR18 a rollback that runs is not asked
kf '    if db.rollback_running(&project).map_err(text)?.is_some() {' \
   '    if false && db.rollback_running(&project).map_err(text)?.is_some() {' \
   what_was_said_since_the_press_stops_the_merge

# FBR19 (afb95 r8 L3) a send-back of the same millisecond as its done is lost
km 'f.mark.item == item && f.at <= at)' \
   'f.mark.item == item && f.at < at)' \
   a_send_back_is_put_after_its_done_and_as_early_as_it_can_be

# FBR20 a send-back is put last, after what was claimed since
km 'put.entry(until.max(last + 1))' \
   'put.entry(until.max(last + 1).max(filed.len()))' \
   a_send_back_is_put_after_its_done_and_as_early_as_it_can_be

# FBR21 the cell a task goes back to is not read
ks $'WHERE to_cell IN (\'plan\', \'code\')' \
   $'WHERE to_cell IN (\'no_cell\')' \
   what_was_said_since_the_press_stops_the_merge

# FBR22 (r10a 2) what a seat made with no task in hand goes though no list has it
kb '            let of = |c: &&str| under.contains(c) && shown.early.iter().any(|e| e == *c);' \
   '            let of = |c: &&str| under.contains(c) || shown.early.iter().any(|e| e == *c);' \
   work_of_no_task_is_merged_only_as_its_reviewers_were_shown_it

# FBR23 (r10a 4, afb95 on 44092c195 L3) the list of another seat's done is taken
kb '            let shown = to.filter(|l| l.writer == s.seat).unwrap_or_default();' \
   '            let shown = to.filter(|l| !l.writer.is_empty()).unwrap_or_default();' \
   work_of_no_task_is_merged_only_as_its_reviewers_were_shown_it

# FBR24 (r10a 6) the work of a task still in hand goes by the next list
kb '        if s.loose && !moved {' \
   '        if !moved {' \
   what_is_left_of_a_task_given_away_goes_by_the_next_list

# FBR25 (r10a 6) what is left of a task given away has no way out
kb '            self.away.insert(item.to_owned());' \
   '            self.away.remove(item);' \
   what_is_left_of_a_task_given_away_goes_by_the_next_list

# FBR26 (r10b, afb95 L1) what no mark holds is not listed on the done
kb '    out.extend(left.into_iter().map(|c| (c, None)));' \
   '    out.extend(left.into_iter().take(0).map(|c| (c, None)));' \
   a_done_lists_what_was_there_before_its_claim_and_is_of_no_task

# FBR27 what a passed done lists is listed and said again
kb '            left.retain(|c| !(seen.contains(c) && l.early.iter().any(|e| e == *c)));' \
   '            left.retain(|c| !(seen.is_empty() && l.early.iter().any(|e| e == *c)));' \
   a_done_lists_what_was_there_before_its_claim_and_is_of_no_task

# FBR28 (afb95 on 44092c195 L2) handed in again, a done leaves out what its last one listed
kb '    let other = |i: &str| if i == item { Ok(None) } else { passed(i) };' \
   '    let other = |i: &str| if i.is_empty() { Ok(None) } else { passed(i) };' \
   a_done_lists_what_was_there_before_its_claim_and_is_of_no_task

# FBR29 (afb95 on 44092c195 L3) of a task another seat claimed first, the gap is not listed
kb '    let (under, brought) = (g.under(claim), g.under(head));' \
   '    let (under, brought) = (g.under(claim), g.under(claim));' \
   a_done_lists_what_was_there_before_its_claim_and_is_of_no_task

# FBR30 (aeb5c on 28938b4e7 L3) the task claimed at the end is given away, and no done lists it
kb '            out[n].claim = Some(item.to_owned());' \
   '            out[n].claim = Some(item.to_owned()).filter(|_| false);' \
   what_was_there_before_a_task_given_away_goes_to_the_seats_next_one

# FBR31 with another task in hand it waits for the next claim
kb '            self.settle(out, &next);' \
   '            let _ = next; // knife' \
   what_was_there_before_a_task_given_away_goes_to_the_seats_next_one

# FBR32 one the seat handed in itself moves too
kb '        if !self.now.remove(item) {' \
   '        if !self.now.remove(item) && item.is_empty() {' \
   what_was_there_before_a_task_given_away_goes_to_the_seats_next_one

# FBR33 (L4) listed and waiting for its passes: merged
kb 'handed(item).map(|l| l.filter(|l| !l.waits));' \
   'handed(item).map(|l| l.filter(|l| !l.waits || !l.head.is_empty()));' \
   work_listed_by_a_done_not_passed_yet_waits_for_that_task

# FBR34 and not said as that task's
kb '                add(&mut items, i, mine.iter().copied().filter(of));' \
   '                add(&mut items, i, mine.iter().copied().filter(of).take(0));' \
   work_listed_by_a_done_not_passed_yet_waits_for_that_task

# FBR35 (afb95 on fda665d43 L1) what a done not passed yet lists goes off the next one's list
kb '        if let Some(l) = passed(&m.item)?.filter(|l| !l.waits) {' \
   '        if let Some(l) = passed(&m.item)?.filter(|l| !l.waits || !l.head.is_empty()) {' \
   what_a_done_not_passed_yet_lists_is_listed_again

# FBR0 the control: a change to a comment only must leave every test of it green (R18)
python3 -I - crates/aibd/src/dev_flow_brings.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The most commits an answer names one by one."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FBR0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_brings::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines()
          if ln.startswith("test dev_flow_brings::tests::") and ln.rstrip().endswith(" ok"))
ok = p.returncode == 0 and ran >= 9
print(f"KNIFE FBR0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
