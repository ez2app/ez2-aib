#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.4.5 A, the tool a seat works the flow with (做法 r2; afb95, 18992, aeb5c r2):
# crates/aibd/src/dev_flow_tool.rs (the tool), dev_flow_read.rs (which seats, what one reads), and
# where they are asked (seats.rs, dev_flow_split.rs, dev_flow_council.rs, dev_flow_api.rs,
# dev_flow_steps.rs, crates/aib-store/src/flow.rs).
# Each knife breaks one protection and must turn its own test red (scripts/knife.py: BITES only
# when the named test is among the failed).
# Run from the repo root.
# Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
ta() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_read.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
tr_() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_read.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_read::tests::; }
tw() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_tool.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_tool::tests::; }
ts() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib "seats::"; }

# DFT1 (T6, afb95 L2) a seat of any mode works the flow with its token
python3 -I scripts/knife.py crates/aibd/src/dev_flow_read.rs \
   '    flow_mode_may(mode.as_deref())' '    flow_mode_may(mode.as_deref()) || mode.is_some()' \
   --expect-fail a_seats_token_does_none_of_the_persons_dev_flow_acts \
   -- cargo test -p aibd --locked --test dev_flow_page_only
# DFT2 (T6, afb95 r2 N1) only the acts known today are gated
tr_ '    t.is_some_and(|t| t.starts_with("dev_flow_"))' \
    '    t.is_some_and(|t| crate::dev_flow_api::ACTS.contains(&t))' \
    an_act_is_the_flows_by_the_beginning_of_its_name
# DFT3 (T6, R25) a seat whose mode is not known goes through
tr_ '    crate::seat_pending::mode_may_read(mode)' \
    '    crate::seat_pending::mode_may_read(mode) || mode.is_none()' \
    an_act_is_the_flows_by_the_beginning_of_its_name
# DFT4 (T6) a safe seat reads a council, a GET with no act
python3 -I scripts/knife.py crates/aibd/src/dev_flow_council.rs \
   'match crate::dev_flow_read::mode_refusal(&st, &seat).await {' \
   'match crate::dev_flow_read::mode_refusal(&st, &seat).await.filter(|r| r.code.is_empty()) {' \
   --expect-fail a_seats_token_does_none_of_the_persons_dev_flow_acts \
   -- cargo test -p aibd --locked --test dev_flow_page_only
# DFT5 (T9) one read more a minute
tr_ '    if crate::seat_pending::take_up_to(recent, seat, now, PER_MINUTE) {' \
    '    if crate::seat_pending::take_up_to(recent, seat, now, PER_MINUTE + 1) {' \
    a_seat_reads_sixty_times_a_minute
# DFT6 (T3) an archived seat's token still reads
ta '    if !here {' '    if !here && seat.is_empty() {' a_seat_reads_its_own_task_and_no_other
# DFT7 (T3) a reviewer reads the tasks of every small item
ta '        if m == minor && *t != item.id' '        if m.len() == minor.len() && *t != item.id' \
   a_reviewer_reads_the_other_tasks_of_the_small_item
# DFT8 (T4, afb95 L1) another's review is shown before its own is handed in
ta '            && !t.about.as_deref().is_some_and(|a| mine.contains(a))' '            && mine.len() > 9' \
   a_reviewer_sees_anothers_review_only_after_its_own
# DFT9 (T4) the same, asked for by its id
ta '        if hidden(t) {' '        if hidden(t) && t.row.id.is_empty() {' \
   a_reviewer_sees_anothers_review_only_after_its_own
# DFT10 (T4) the person's own words of a 不對 are read
ta '    if is(t.row, TicketKind::Verdict) {' \
   '    if is(t.row, TicketKind::Verdict) && t.row.id.is_empty() {' \
   a_seat_never_reads_the_persons_words_of_a_not_ok
# DFT11 (T9) a read has no size
ta '    if v.to_string().len() > READ_MAX {' '    if v.to_string().len() > READ_MAX * 9 {' \
   a_read_too_big_names_its_tickets_and_each_is_read_whole
# DFT12 (T3, afb95 r2 N2) any member of the talk reads the tree
python3 -I scripts/knife.py crates/aibd/src/dev_flow_split.rs \
   '    if !breaker.is_some_and(|n| n.seat == who && n.member) {' \
   '    if !breaker.is_some_and(|n| !who.is_empty() && n.member) {' \
   --expect-fail the_breaker_alone_reads_the_tree \
   -- cargo test -p aibd --locked --lib dev_flow_split::tests::
# DFT13 (T8, 18992 M1) the step machine plans a review of an old ticket
python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs \
   '        named_latest(f, &done.id)?;' '        named_latest(f, f.about.unwrap_or(&done.id))?;' \
   --expect-fail the_step_machine_asks_which_ticket_a_review_names_and_hands_it_on \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DFT14 (T8) the write's own transaction does not ask again
python3 -I scripts/knife.py crates/aib-store/src/flow.rs \
   '                if now != *about {' '                if now != *about && now.is_empty() {' \
   --expect-fail a_review_whose_done_changed_in_between_is_not_written \
   -- cargo test -p aib-store --locked --lib flow::tests::
# DFT15 (T8) a review that names no ticket is taken
python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs \
   '        (None, TicketKind::Review) => {' '        (None, TicketKind::Review) if b.body.is_empty() => {' \
   --expect-fail a_review_of_a_done_that_changed_is_refused \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DFT16 (T2) an act registered nowhere
python3 -I scripts/knife.py crates/aibd/src/dev_flow_read.rs \
   '    crate::dev_flow_custom::DECLINE,' '    crate::dev_flow_custom::CREATE,' \
   --expect-fail every_act_is_the_tools_or_not_given_or_the_persons \
   -- cargo test -p aibd --locked --lib dev_flow_tool::tests::
# DFT17 (T1, R29) a key the do does not take is left out in silence
tw '        .find(|k| *k != "do" && !d.keys.contains(&k.as_str()))' '        .find(|k| *k == "no_such_key")' \
   each_do_sends_its_act_and_its_own_keys
# DFT18 (T12, aeb5c L1) an example lacks a key its reader must have
tw '"adjust":"what I change now",' '' the_examples_are_taken_by_their_readers
# DFT19 (T11, afb95 N2) two processes with one process id make one key
tw '    format!("mcp-{pid}-{salt}-{said}")' '    format!("mcp-{pid}-{}-{said}", salt.len())' \
   a_key_is_one_call_of_one_process
# DFT20 (T10, afb95 L4) an act of the tool has no row for the gate
python3 -I scripts/knife.py crates/aibd/src/dev_flow_custom.rs \
   '    (crate::dev_flow_read::TASK_READ, READS),' '    ("no_such_act", READS),' \
   --expect-fail every_act_of_the_tool_has_a_row_with_no_class \
   -- cargo test -p aibd --locked --lib dev_flow_tool::tests::
# DFT21 (T5) claude is let use the tool in every mode
ts '    if crate::dev_flow_read::flow_mode_may(Some(mode)) {' '    if !mode.is_empty() {' \
   only_a_work_or_dgrs_seat_is_let_use_the_flow_tool
# DFT22 (T5) codex is given the tool in every mode
ts '    let flow = crate::dev_flow_read::flow_mode_may(Some(mode));' '    let flow = !mode.is_empty();' \
   a_codex_seat_gets_the_talk_tools_as_settings

# DFT23 (T8, afb95 N2) the step machine plans a review of an old claim
python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs \
   '        named_latest(f, &claim.id)?;' '        named_latest(f, f.about.unwrap_or(&claim.id))?;' \
   --expect-fail the_step_machine_asks_which_claim_a_plans_review_names \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DFT24 (T8, afb95 N2) the write asks a plan's review of the done
python3 -I scripts/knife.py crates/aib-store/src/flow.rs \
   '        ReviewOf::Plan => TicketKind::Claim,' '        ReviewOf::Plan => TicketKind::Done,' \
   --expect-fail a_review_whose_done_changed_in_between_is_not_written \
   -- cargo test -p aib-store --locked --lib flow::tests::
# DFT25 (afb95 L1) the breaker is given the words of a role too
python3 -I scripts/knife.py crates/aibd/src/dev_flow_team.rs \
   '                "id": r["uid"], "name": r["name"],' '                "id": r["uid"], "name": r["what"],' \
   --expect-fail the_choices_are_ids_and_names_only \
   -- cargo test -p aibd --locked --lib dev_flow_team::tests::

# DFT26 (afb95 f84426833 L1) the built-in roles are not among the choices
python3 -I scripts/knife.py crates/aibd/src/dev_flow_team.rs \
   '    let roles: Vec<Value> = role_rows(l)' '    let roles: Vec<Value> = role_rows(l)[6..]' \
   --expect-fail a_team_made_from_the_choices_alone_is_taken \
   -- cargo test -p aibd --locked --lib dev_flow_team::tests::
# DFT0 the control: a change to a comment only must leave the tool's tests green (R18)
python3 -I - crates/aibd/src/dev_flow_tool.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The tool's name, and as claude's"
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DFT0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, "/// (control) The tool's name, and as claude's", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib",
                        "dev_flow_tool::tests::"], capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
ran = sum(1 for ln in (p.stdout + p.stderr).splitlines()
          if ln.startswith("test dev_flow_tool::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 9
print(f"KNIFE DFT0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
