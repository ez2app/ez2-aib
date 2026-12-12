#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 5.1.4, the tree by hand (FLOW 甲段其餘 做法 r2 §A; 18992 r1 核過): moves, 先不做 and
# 怎麼試 a line a number, in crates/aib-store/src/flow.rs (the file's rules), crates/aibd/src/
# dev_flow_api.rs (the acts) and apps/web/dist/dev-flow.js (the page). Each knife breaks one rule
# and must turn its own test red (scripts/knife.py: BITES only when the named test is among the
# failed). Run from the repo root. Picked up by the crate-knives job (job rust, the default), as
# knives-dev-flow-api-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kd() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kf() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_split.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# FH1 繞圈不查: a move under itself or under what is under it is not looked for
ks '                Some(p) => is_under(&tx, p, &item.id)?,' \
   '                Some(p) => false && is_under(&tx, p, &item.id)?,' \
   a_move_checks_the_tree_rev_loops_and_depth_in_its_transaction
# FH2 tree_rev 不比: a move at a tree_rev read before another change goes through
ks '            if project.tree_rev != m.tree_rev {' \
   '            if project.tree_rev != m.tree_rev && false {' \
   a_move_checks_the_tree_rev_loops_and_depth_in_its_transaction
# FH3 what sits under the item is not counted: the subtree goes deeper than three levels
ks '            if level + depth_under(&tx, &item.id)? > ITEM_LEVEL_MAX {' \
   '            if level + 0 * depth_under(&tx, &item.id)? > ITEM_LEVEL_MAX {' \
   a_move_checks_the_tree_rev_loops_and_depth_in_its_transaction
# FH4 what sits under the item keeps its old level when the item moves
ks '                params![item.id, level - item.level],' \
   '                params![item.id, 0],' \
   a_move_checks_the_tree_rev_loops_and_depth_in_its_transaction
# FH5 條號重排: the lines in force are numbered 1, 2, … again when read
ks '        "SELECT t.n, t.text FROM item_tests t' \
   '        "SELECT ROW_NUMBER() OVER (ORDER BY t.n), t.text FROM item_tests t' \
   test_lines_keep_their_numbers_and_one_taken_off_leaves_a_gap
# FH6 空號再用: a new line takes the count of the lines in force plus one, an empty number again
ks '        "SELECT COALESCE(MAX(n), 0) + 1 FROM item_tests WHERE item = ?1",' \
   '        "SELECT COUNT(*) + 1 FROM item_tests t WHERE t.item = ?1 AND t.active = 1 AND t.rowid = (SELECT MAX(q.rowid) FROM item_tests q WHERE q.item = t.item AND q.n = t.n)",' \
   test_lines_keep_their_numbers_and_one_taken_off_leaves_a_gap
# FH7 刪一條沒刪: a line left out of the edit stays in force
ks '                insert_line(tx, item, l.n, rev, &l.text, false, at)?;' \
   '                insert_line(tx, item, l.n, rev, &l.text, true, at)?;' \
   test_lines_keep_their_numbers_and_one_taken_off_leaves_a_gap
# FH8 先不做真的刪: the project's read has no item that is put aside
ka '            v["aside"] = a;' \
   '            let _ = a; return Value::Null;' \
   three_levels_reordered_and_put_aside_are_there_after_a_reopen
# FH9 an item put aside already is put aside again (another row, its time and reason the new ones)
kd '                return refused(tx, &key, keep, FlowRefused::AlreadyDeferred);' \
   '                let _ = FlowRefused::AlreadyDeferred;' \
   the_same_key_moves_and_puts_aside_once
# FH10 a version 2 file opens with no lines: 怎麼試 is not cut into numbered lines
ks '        lines_from_text(tx)?;' \
   '        let _ = lines_from_text; // knife' \
   a_version_2_file_gets_each_items_lines_numbered_from_its_text
# FH11 the lines' rows can be changed in place: no append-only triggers on item_tests
ks '        since: 3,' \
   '        since: 99,' \
   item_tests_are_only_added

# FH12 席能送: a seat's token moves an item
ka '        FlowAct::ItemMove => WhoMay::PageOnly,' \
   '        FlowAct::ItemMove => WhoMay::PageAndSeat,' \
   a_seat_sends_none_of_the_hand_acts
# FH13 席能送: a seat's token puts an item aside
kf '        SplitAct::Skip => SplitWho::PageOnly,' \
   '        SplitAct::Skip => SplitWho::Breaker,' \
   a_seat_sends_none_of_the_hand_acts
# FH14 a move refused for its tree_rev is not kept under its key (the same send is tried again)
ka '        FlowRefused::TreeStale(_) => KeptUnderKey::Yes,' \
   '        FlowRefused::TreeStale(_) => KeptUnderKey::No,' \
   two_pages_moving_items_under_each_other_the_second_is_refused
# FH15 a move under its own item is answered as another refusal, not item_cycle
ka '            "item_cycle",' \
   '            "too_deep",' \
   two_pages_moving_items_under_each_other_the_second_is_refused
# FH16 (R11) the same key moves again: the key is made new for each send
ka '    let w = db.move_item(m, key, kept, item_done).map_err(read_failed)?;' \
   '    let w = db.move_item(m, ReqKey { req_key: format!("{}{}", key.req_key, fresh.id), ..key }, kept, item_done).map_err(read_failed)?;' \
   the_same_key_moves_and_puts_aside_once
# FH17 a position below 1 is taken
ka '    if b.position < 1 {' \
   '    if b.position < i64::MIN + 1 {' \
   a_key_the_hand_acts_do_not_take_is_unknown_field
# FH18 先不做 with no reason is taken
kf '    if !line_ok(&b.why, REASON_MAX) {' \
   '    if false && !line_ok(&b.why, REASON_MAX) {' \
   a_key_the_hand_acts_do_not_take_is_unknown_field
# FH19 a line with a line break in it is taken
ka "    let odd = |c: char| c.is_control() || aib_plugin::info::is_direction_control(c);" \
   "    let odd = |c: char| (c.is_control() && c != '\\n') || aib_plugin::info::is_direction_control(c);" \
   a_key_the_hand_acts_do_not_take_is_unknown_field
# FH20 the lines are not in the item's answer: the page cannot show a number
ka '            .map(|l| json!({ "n": l.n, "text": l.text }))' \
   '            .map(|l| json!({ "text": l.text }))' \
   taking_a_middle_line_off_keeps_the_other_numbers
# FH21 the tree's read answers with the plugin off
ka 'fn project_items_answer(on: bool, opened: Opened, id: &str) -> Said {' \
   'fn project_items_answer(_on: bool, opened: Opened, id: &str) -> Said { let on = true;' \
   the_plugin_off_answers_plugin_off_on_the_tree_and_its_acts

# FH22 (§A 1, 甲段其餘 完成單 r1: the aibd test had no knife of its own) the tree read after a
# reopen gives the items in another order than the one the person put them in
ka '    let items: Vec<Value> = t.items.iter().map(view).collect();' \
   '    let items: Vec<Value> = t.items.iter().rev().map(view).collect();' \
   three_levels_reordered_and_put_aside_are_there_after_a_reopen

# FHP1 an item's name put into the page as HTML
kp "head.appendChild(el('span', 'dfnm', String(it.name || '')));" \
   "{ const x = el('span', 'dfnm'); x.innerHTML = String(it.name || ''); head.appendChild(x); }"
# FHP2 a move sent without the tree_rev the page read
kp "send({ type: 'dev_flow_item_move', item: it.id, parent: parent || null, position, tree_rev: tree.tree_rev })" \
   "send({ type: 'dev_flow_item_move', item: it.id, parent: parent || null, position, tree_rev: 0 })"
# FHP3 the page numbers 怎麼試 itself (1, 2, … again)
kp ".map((x) => ({ n: x.n, text: x.inp.value.trim() }))" \
   ".map((x, i) => ({ n: i + 1, text: x.inp.value.trim() }))"

# FH0 the control: a change to a comment only must leave every test these knives use green (R18)
python3 -I - crates/aibd/src/dev_flow_api.rs crates/aib-store/src/flow.rs <<'PY'
import subprocess, sys
api, store = sys.argv[1], sys.argv[2]
marks = [(api, "/// 先不做: the time is the request's, the reason the person's; the item stays."),
         (store, "/// How many levels sit under `item` (0: nothing does).")]
origs = {}
for f, old in marks:
    origs[f] = open(f, encoding="utf-8").read()
    if origs[f].count(old) != 1:
        print("KNIFE FH0 control: pattern not found once; nothing changed"); sys.exit(2)
runs = [(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::"],
         "test dev_flow_api::tests::", 29),
        (["cargo", "test", "-p", "aib-store", "--locked", "--lib", "flow::tests::"],
         "test flow::tests::", 35)]
ok = True
try:
    for f, old in marks:
        open(f, "w", encoding="utf-8").write(origs[f].replace(old, old + " (control)", 1))
    for cmd, prefix, least in runs:
        p = subprocess.run(cmd, capture_output=True, text=True)
        out = p.stdout + p.stderr
        ran = sum(1 for ln in out.splitlines() if ln.startswith(prefix) and ln.rstrip().endswith("ok"))
        good = p.returncode == 0 and ran >= least
        print(f"KNIFE FH0 control {cmd[3]}: {'GREEN' if good else 'RED'} rc={p.returncode} ran_ok={ran}")
        ok = ok and good
finally:
    for f, _ in marks:
        open(f, "w", encoding="utf-8").write(origs[f])
sys.exit(0 if ok else 1)
PY
