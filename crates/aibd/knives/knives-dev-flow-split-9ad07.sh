#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 5.1.1-5.1.3, a confirmed draft broken down into four layers, its order and 先不做
# (乙段 5.1 做法 r3; aeb5c r1/r2, 18992 r1): crates/aibd/src/dev_flow_split.rs, the rules of
# crates/aib-store/src/flow.rs it answers with (dev-flow.sqlite version 13) and the page
# apps/web/dist/dev-flow-split.js. Each knife breaks one protection and must turn its own test red
# (scripts/knife.py: BITES only when the named test is among the failed); the DSP number in a
# test's comment is the test's. Run from the repo root. Picked up by the crate-knives job (job
# rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kp() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_split.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }
kf() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }

# DSP1 (DSP4, aeb5c r1 M2 / r2 knife) a draft row neither broken down nor skipped is taken
kp '    if !dropped.is_empty() {' \
   '    if false && !dropped.is_empty() {' \
   a_row_neither_broken_down_nor_skipped_is_refused
# DSP2 (DSP3, 18992 r1 N1) any member of the thread hands in the breakdown, not the breaker only
kp '    if breaker.seat != who || !breaker.member {' \
   '    if !breaker.member {' \
   only_the_breaker_hands_in_the_breakdown
# DSP3 (DSP2, R33) a minor item names a row only an older draft version had
kp '    if it.from_rows.iter().any(|r| !rows.contains(r)) {' \
   '    if false && it.from_rows.iter().any(|r| !rows.contains(r)) {' \
   a_minor_item_names_rows_of_this_draft_version
# DSP4 (DSP2, 第 6 節小項目第 1 條) a minor item names no row of the draft
kp '    if level == LEVEL_MINOR && it.from_rows.is_empty() {' \
   '    if false && level == LEVEL_MINOR && it.from_rows.is_empty() {' \
   a_minor_item_names_rows_of_this_draft_version
# DSP5 (DSP5, 18992 r1 L2) 501 items are taken
kp '    if items.is_empty() || items.len() > ITEMS_MAX {' \
   '    if items.is_empty() {' \
   a_breakdown_past_its_limits_is_refused_and_nothing_is_written
# DSP6 (DSP6, r3) needs that go round are taken
kp '    if let Some(round) = needs_cycle(&edges) {' \
   '    if let Some(round) = needs_cycle(&edges).filter(|_| false) {' \
   needs_are_keys_of_the_tree_and_never_a_round
# DSP7 (DSP6, r3) an item needs its own parent
kp '            if up.contains(n) || above(items, at, n).iter().any(|a| a == k) {' \
   '            if false && (up.contains(n) || above(items, at, n).iter().any(|a| a == k)) {' \
   needs_are_keys_of_the_tree_and_never_a_round
# DSP8 (DSP1, 第 6 節小項目第 4 條) four lines of 怎麼試 are not marked 太大
kp '                too_big: it.how_to_test.len() > TOO_BIG_LINES,' \
   '                too_big: it.how_to_test.len() > TOO_BIG_LINES + 1,' \
   a_breakdown_from_the_breaker_is_four_layers_and_reads_again
# DSP9 (DSP1, 第 5 條) shared_base does not go first among its siblings, no order_hint
kp '        list.sort_by_key(|i| !items[*i].shared_base);' \
   '        list.sort_by_key(|i| items[*i].shared_base && false);' \
   a_breakdown_from_the_breaker_is_four_layers_and_reads_again
# DSP10 (DSP1, 18992 r1 L2) a breakdown writes no event
kp '        journal_new(&db, cx.store, FlowTable::Breakdowns, &row.id);' \
   '        let _ = (&db, cx.store, &row.id);' \
   a_breakdown_from_the_breaker_is_four_layers_and_reads_again
# DSP11 (DSP1) the breaker's token hands in nothing (the act is the page's)
kp '        SplitAct::Submit => SplitWho::Breaker,' \
   '        SplitAct::Submit => SplitWho::PageOnly,' \
   a_breakdown_from_the_breaker_is_four_layers_and_reads_again
# DSP12 (DSP3, 18992 r1 N1) the page names a breaker who is not in the thread
kp '    if !cx.member_now(&talk.thread_id, &breaker) {' \
   '    if false && !cx.member_now(&talk.thread_id, &breaker) {' \
   only_the_breaker_hands_in_the_breakdown
# DSP13 (DSP8, R24) 確認怎麼試 locks without the owner's window
kp '    if said != WindowSaid::Approved {' \
   '    if false && said != WindowSaid::Approved {' \
   a_confirmed_how_to_test_is_not_the_ais_to_change
# DSP14 (DSP13, aeb5c r1 M1) a task worked now is put aside with no confirm naming its cell
kp '    if !running.is_empty() && !b.running_ok {' \
   '    if false && !running.is_empty() && !b.running_ok {' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP15 (DSP13, 18992 r1 L3) the 先不做 leaves the task's span running (waits for the AI)
kp '        close: planned.as_ref().map(|p| p.close.clone()).unwrap_or_default(),' \
   '        close: Vec::new(),' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP16 (DSP13, aeb5c r1 M1) the 請停 does not say the cell
kp '                text: stop_words(&r.item, r.n, &r.cell),' \
   '                text: String::new(),' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP17 (DSP13, aeb5c r1 M1) 加回來 does not open the cell it was in again
kp '    if last.end_at.is_none() || last.result.as_deref() != Some(INTERRUPTED) {' \
   '    if true || last.end_at.is_none() || last.result.as_deref() != Some(INTERRUPTED) {' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP18 (DSP13, 18992 r1 L3) a ticket on a task put aside is filed
kf '            if let Some(r) = split_bar_in(&tx, &item, t.kind)? {' \
   '            if let Some(r) = split_bar_in(&tx, &item, t.kind)?.filter(|_| false) {' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP19 (DSP13) a held step moves a task put aside
kf '            if aside_in(&tx, &w.step.item)? {' \
   '            if aside_in(&tx, &w.step.item)? && false {' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP20 (DSP7, 18992 r1 L1 knife) the tree reads every item of the project, both versions
kf '    let latest = latest_split_in(c, project)?.map(|v| v.to_string());' \
   '    let latest = latest_split_in(c, project)?.map(|v| v.to_string()).filter(|_| false);' \
   the_tree_now_is_the_latest_breakdown_and_a_claim_closes_it
# DSP21 (DSP9, 5.1.2) a broken-down item moves under another parent
kf '                if m.parent != item.parent {' \
   '                if false && m.parent != item.parent {' \
   a_broken_down_item_moves_among_its_siblings_only
# DSP22 (DSP12, aeb5c r1 L1 / r2 knife) the flow's own 先不做 is not counted: the last major goes
kf '    if split && majors_left(now, aside) > 0 && majors_left(now, &out) == 0 {' \
   '    if split && majors_left(now, aside) > 0 && majors_left(now, &[aside, &[item.to_owned()][..]].concat()) == 0 {' \
   the_last_major_stays_even_through_the_flows_own
# DSP23 (DSP11, aeb5c r1 M3 / r2 N1 knife) a task brought back leaves the minor the flow put aside
kf '                    back.push(was);' \
   '                    back.truncate(1); let _ = was;' \
   a_task_brought_back_brings_back_the_minor_the_flow_put_aside
# DSP24 (DSP10, 第 6 節) a child comes back under a parent the person put aside
kf '                    if was.who != BY_FLOW {' \
   '                    if false && was.who != BY_FLOW {' \
   a_deferred_major_takes_all_under_it_and_comes_back_to_its_place
# DSP25 (DSP8, 第 2 條) a breakdown changes a 怎麼試 the person confirmed
kf '                    if test_lines(&text) != test_lines(&it.how_to_test) {' \
   '                    if false && test_lines(&text) != test_lines(&it.how_to_test) {' \
   a_confirmed_how_to_test_is_not_the_ais_to_change
# DSP26 (DSP7) 重拆 is taken after a task was claimed
kf '            if started_in(&tx, &b.project)? {' \
   '            if started_in(&tx, &b.project)? && false {' \
   the_tree_now_is_the_latest_breakdown_and_a_claim_closes_it
# DSP27 (DSS1) a version 10 file is not brought to the split version
ks '    if from < V_SPLIT {' \
   '    if from < V_SPLIT && false {' \
   a_version_10_file_comes_to_the_split_version_with_every_table
# DSP28 (DSP17, R2 R15) the breakdown page reads on a timer
python3 -I scripts/knife.py apps/web/dist/dev-flow-split.js \
   "  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   "  setInterval(load, 5000); document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   --expect-fail the_page_shows_the_breakdown_from_the_route_and_its_events \
   -- cargo test -p aibd --locked --lib dev_flow_split::tests::
# DSP29 (DSP17, R22) a word of the page is not the glossary's
python3 -I scripts/knife.py apps/web/dist/dev-flow-split.js \
   'e_reason: "이유는 200자까지입니다." }' \
   'e_reason: "이유는 200자까지." }' \
   --expect-fail the_page_shows_the_breakdown_from_the_route_and_its_events \
   -- cargo test -p aibd --locked --lib dev_flow_split::tests::

# DSP0 the control: a change to a comment only must leave every dev_flow_split test green (R18)
python3 -I - crates/aibd/src/dev_flow_split.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// 第 N 格 of `cell` (0: not one of the task's cells)."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DSP0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_split::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow_split::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 17
print(f"KNIFE DSP0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
