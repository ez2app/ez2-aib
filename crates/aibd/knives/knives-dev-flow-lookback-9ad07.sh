#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.2.3 回頭看 (FLOW 3.2.3 做法 r4; aeb5c r3 L1, r4; 18992 r2 N1): the fifth cell's
# sheet (crates/aibd/src/dev_flow_lookback.rs), the claim held by letters not closed
# (crates/aibd/src/dev_flow_steps.rs), the close at a rev (crates/aibd/src/messages.rs), the act's
# table (crates/aibd/src/dev_flow_api.rs) and the table `lookbacks` (crates/aib-store/src/flow.rs);
# each walked from the start in dev_flow_api's tests (mod lookback) or flow's. Each knife breaks
# one rule and must turn its own test red (scripts/knife.py: BITES only when the named test is
# among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default); no aibd.yml step of its own.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kl() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_lookback.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kk() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_desk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
km() { python3 -I scripts/knife.py crates/aibd/src/messages.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kq() { python3 -I scripts/knife.py crates/aib-store/src/messages.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kf() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }

# DLB1 (aeb5c r3 L1 (a), r3 M1) no check of all revs first: a letter changed after it was read is
# closed around (the first one closed, the changed one failed: read_partial, not read_stale)
kl '    if !stale.is_empty() {' \
   '    if false && !stale.is_empty() {' \
   a_letter_changed_after_it_was_read_closes_nothing
# DLB2 (aeb5c r3 L1 (b); afb95 r1 L1) a letter not read yet is closed at the rev making it read
# leaves, whatever it is: one changed between the check and its close is closed anyway (ok, not
# read_partial)
kl '    if after != rev + 1 {' \
   '    if false && after != rev + 1 {' \
   a_letter_changed_while_the_sheet_closes_leaves_a_partial_row
# DLB3 (messages.rs, the same rule one floor down) seat_done's close at a rev does not compare it:
# a letter the seat read already and changed meanwhile is closed at the AI's rev
km '    if row.rev != rev {' \
   '    if false && row.rev != rev {' \
   the_same_key_gives_the_partial_answer_again_and_closes_nothing_more
# DLB4 (r4 M3) a queued letter is not made read before it is closed: the rev in the words is one
# a close cannot take
kl 'if l.read {' \
   'if true {' \
   the_rev_in_the_words_is_the_one_the_sheet_closes_at
# DLB5 (r4 M1) a how that is not one line gets past the check of all: the first letter is closed
kl 'let bad_how = b.read.iter().find(|l| !how_ok(id, &l.how))?;' \
   'let bad_how = b.read.iter().find(|l| false && !how_ok(id, &l.how))?;' \
   a_how_that_is_not_one_line_closes_nothing
# DLB6 (18992 r2 N1, R26 one way) the person's, system:next's and system:flow's letters count as
# unread
kl '    from.starts_with("seat:") && from != me' \
   '    from != me' \
   the_persons_and_the_systems_letters_are_not_unread_and_hold_no_claim
# DLB7 (R26 the other way) another seat's letter does not count: nothing is named missing
kl '    from.starts_with("seat:") && from != me' \
   '    from.starts_with("seat:") && from != me && false' \
   every_letter_is_named_and_each_is_closed_with_its_own_reason
# DLB8 (§6 4) a sheet that leaves a letter out is taken (only the extra ones refused)
kl '    let letters_off = !missing.is_empty() || !extra.is_empty() || named_set.len() != named.len();' \
   '    let letters_off = !extra.is_empty() || named_set.len() != named.len();' \
   every_letter_is_named_and_each_is_closed_with_its_own_reason
# DLB9 (§6 5) a letter after the sheet does not hold the next claim
kd '        if open.is_empty() {' \
   '        if true || open.is_empty() {' \
   a_letter_after_the_sheet_holds_the_next_claim
# DLB10 (§6 6) any seat hands in a sheet on another's task
kl '    if !writers.iter().any(|w| w == seat) {' \
   '    if false && !writers.iter().any(|w| w == seat) {' \
   only_the_writer_hands_in_a_sheet_at_the_fifth_cell
# DLB11 (§6 6) a sheet on a task not at the fifth cell is taken
kl '    if cell.as_deref() != Some(LOOKBACK) {' \
   '    if false && cell.as_deref() != Some(LOOKBACK) {' \
   only_the_writer_hands_in_a_sheet_at_the_fifth_cell
# DLB12 (§6 6) the act is the page's too: who_may says it is not the seat's only
ka 'FlowAct::LookbackSubmit => WhoMay::SeatOnly, // 3.2.3' \
   'FlowAct::LookbackSubmit => WhoMay::PageAndSeat, // 3.2.3' \
   only_the_page_plans_names_and_gives_a_verdict
# DLB13 (§6 3) an empty adjust is taken
kl '    if b.adjust.trim().is_empty() {' \
   '    if false && b.adjust.trim().is_empty() {' \
   adjust_is_required_and_others_moved_counts_from_the_last_look_back
# DLB14 (§6 3) others_moved counts from the first claim every time, not from the last look back
kl '    if let Some(l) = last {' \
   '    if let Some(l) = last.filter(|_| false) {' \
   adjust_is_required_and_others_moved_counts_from_the_last_look_back
# DLB15 (r2 L3) suggestions and no_suggestions both, or neither, are taken
kl 'b.suggestions.is_empty() != b.no_suggestions' \
   'b.suggestions.is_empty() != b.no_suggestions && false' \
   suggestions_or_none_and_a_summary_of_twenty_characters
# DLB16 (r2 L2) a summary of 19 characters is taken
kl 'pub const SUMMARY_MIN: usize = 20;' \
   'pub const SUMMARY_MIN: usize = 19;' \
   suggestions_or_none_and_a_summary_of_twenty_characters
# DLB17 (§6 8, R33) a task put aside counts in the main item's share (20, not 33)
kl '    mine.retain(|t| !layers.out(t, &aside));' \
   '    mine.retain(|_| true);' \
   a_sheet_with_done_pct_is_refused_and_aibd_counts_the_main_items_share
# DLB18 (§6 1, §3) the writer is not given the fifth cell's words
kk '            "words": words,' '            "words": words.filter(|w| w.is_empty()),' \
   the_fifth_cells_words_and_the_sheets_carry_no_word_another_seat_wrote
# DLB19 (r2 L1) the next task is another seat's
kl '        if writers.iter().any(|s| s == seat) {' \
   '        if writers.iter().any(|s| s != seat) {' \
   after_the_sheet_the_next_task_is_the_same_seats_under_the_same_main_item
# DLB20 (§2) the table `lookbacks` has no append-only triggers: a sheet can be changed (a version
# no step reaches: V_LOOKBACKS + 1 is V_DRAFTS's, whose step would make them after all)
kf '        since: V_LOOKBACKS,' \
   '        since: 99,' \
   a_lookback_is_written_once_and_only_marked_journaled_after
# DLB21 (§2) a file before V_LOOKBACKS is not given the table
kf '        lookbacks_step(tx)?;' \
   '        let _ = lookbacks_step;' \
   a_file_before_lookbacks_gets_the_table_and_keeps_its_rows
# DLB22 (afb95 r1 L1) the fifth cell's words make the letters read (a message.read the seat never
# did, and left so when the step is refused)
kl '    let letters = match inbox.map(|i| unread(i, seat)) {' \
   '    let letters = match inbox.map(|i| { let u = unread(i, seat); if let Ok(v) = &u { for l in v { let _ = i.ready(seat, &l.id); } } u }) {' \
   the_fifth_cells_words_leave_the_letters_unread

# DLB23 (18992 r1 L1) the inbox is read one page only: a letter past the flow's own notes is
# unseen and the claim goes through (fail open)
kl '            let short = rows.len() < page;' \
   '            let short = { let _ = page; true };' \
   a_letter_past_the_first_page_of_the_inbox_still_holds_the_claim
# DLB24 (18992 r1 ③, the library's key rule flow_send keeps) a send key written again is a new row
kq '                if let Some(seen) = seen {' \
   '                if let Some(seen) = seen.filter(|_| false) {' \
   the_fifth_cells_note_sent_again_under_its_key_is_the_same_row

# DLB0 the control: a change to a comment only must leave the tests these knives use green (R18)
python3 -I - crates/aibd/src/dev_flow_lookback.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "// ---- the sheet ----"
names = [
    "lookback::the_fifth_cells_words_and_the_sheets_carry_no_word_another_seat_wrote",
    "lookback::a_sheet_with_done_pct_is_refused_and_aibd_counts_the_main_items_share",
    "lookback::adjust_is_required_and_others_moved_counts_from_the_last_look_back",
    "lookback::every_letter_is_named_and_each_is_closed_with_its_own_reason",
    "lookback::a_letter_changed_after_it_was_read_closes_nothing",
    "lookback::a_letter_changed_while_the_sheet_closes_leaves_a_partial_row",
    "lookback::a_how_that_is_not_one_line_closes_nothing",
    "lookback::the_persons_and_the_systems_letters_are_not_unread_and_hold_no_claim",
    "lookback::the_rev_in_the_words_is_the_one_the_sheet_closes_at",
    "lookback::the_fifth_cells_words_leave_the_letters_unread",
    "lookback::a_letter_past_the_first_page_of_the_inbox_still_holds_the_claim",
    "lookback::the_fifth_cells_note_sent_again_under_its_key_is_the_same_row",
    "lookback::the_same_key_gives_the_partial_answer_again_and_closes_nothing_more",
    "lookback::a_letter_after_the_sheet_holds_the_next_claim",
    "lookback::only_the_writer_hands_in_a_sheet_at_the_fifth_cell",
    "lookback::suggestions_or_none_and_a_summary_of_twenty_characters",
    "lookback::after_the_sheet_the_next_task_is_the_same_seats_under_the_same_main_item",
    "only_the_page_plans_names_and_gives_a_verdict",
]
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DLB0 control: pattern not found once; nothing changed"); sys.exit(2)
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
print(f"KNIFE DLB0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
