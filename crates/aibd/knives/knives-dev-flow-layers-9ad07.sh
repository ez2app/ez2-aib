#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.3.6, 兩種樹的層級 (做法 r2, r3; aeb5c r1 r2, 18992 b610c5aac): what an item is in its
# tree, crates/aib-store/src/flow/layers.rs; who may propose and claim, crates/aib-store/src/flow.rs;
# and who counts by it: the left tree and the board, the card, 回頭看 and whom the flow calls, in
# crates/aibd/src; the page's words and buttons, apps/web/dist/dev-flow.js and dev-flow-card.js.
# Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo
# root. Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kl() { python3 -I scripts/knife.py crates/aib-store/src/flow/layers.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::layers::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kb() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_board.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }
kw() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_waiting.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_card.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# ---- what an item is ----
# FLY1 an empty small item of a broken-down tree is a task
kl '        let at = !broken || self.layer(i) == Some(Layer::Task);' \
   '        let at = !broken || self.layer(i).is_some();' \
   a_task_has_nothing_under_it_and_is_at_the_task_layer_of_a_broken_down_tree
# FLY2 an item with tasks under it is a task too
kl '        at && !self.over.contains(i.id.as_str())' \
   '        at && (i.id.is_empty() || !self.over.is_empty())' \
   a_task_has_nothing_under_it_and_is_at_the_task_layer_of_a_broken_down_tree
# FLY3 what sits under an item put aside is still counted
kl '            .any(|x| x.skip_at.is_some() || aside.contains(&x.id))' \
   '            .take(1).any(|x| x.skip_at.is_some() || aside.contains(&x.id))' \
   a_task_has_nothing_under_it_and_is_at_the_task_layer_of_a_broken_down_tree
# FLY4 a level no such tree has is guessed to be a task
kl '            _ => None,' \
   '            _ => Some(Layer::Task),' \
   a_level_is_a_layer_of_its_own_kind_of_tree
# FLY5 the main item of a broken-down tree is the outline: the whole project
kl '        let major = up.iter().find(|x| self.layer(x) == Some(Layer::Major));' \
   '        let major = up.iter().find(|x| self.layer(x) == Some(Layer::Outline));' \
   the_main_item_is_the_major_one_of_a_broken_down_tree

# ---- proposing, accepting, claiming ----
# FLY6 the small item of a broken-down tree is read as by hand, at the first layer
ks '    if layers::Layer::of(parent.level, broken_down) != Some(layers::Layer::Minor) {' \
   '    if layers::Layer::of(parent.level, broken_down && false) != Some(layers::Layer::Minor) {' \
   a_task_accepted_into_a_broken_down_tree_is_in_the_tree_now
# FLY7 a task accepted has no mark of the breakdown: written, and in no tree
ks '            mark_latest_in(&tx, split, &id, &key.at)?;' \
   '            let _ = split;' \
   a_task_accepted_into_a_broken_down_tree_is_in_the_tree_now
# FLY8 a proposal of an older breakdown is accepted
ks '    if !now.iter().any(|i| i.id == parent.id) {' \
   '    if false && !now.iter().any(|i| i.id == parent.id) {' \
   a_proposal_of_an_older_breakdown_writes_nothing
# FLY9 an empty small item is claimed, and then counted nowhere
ks '        if !under && !layers::Layers::of(&now, &broken).is_task(item) {' \
   '        if false && !under && !layers::Layers::of(&now, &broken).is_task(item) {' \
   an_empty_small_item_of_a_broken_down_tree_is_not_claimed

# ---- who counts ----
# FLY10 the board counts what is above the tasks
kb '    let open = |r: &&Row<'\''_>| r.task && r.state != STATE_CANCELLED;' \
   '    let open = |r: &&Row<'\''_>| r.item.level >= 2 && r.state != STATE_CANCELLED;' \
   the_four_places_count_the_same_tasks_of_a_broken_down_tree
# FLY11 the card does
kc '        .filter(|r| r.state != STATE_CANCELLED && r.task)' \
   '        .filter(|r| r.state != STATE_CANCELLED)' \
   the_four_places_count_the_same_tasks_of_a_broken_down_tree
# FLY12 what was proposed before the breakdown waits for the person for good
kw 'running.contains(q.parent.as_str()) && ' '(running.is_empty() || !q.parent.is_empty()) && ' \
   a_proposal_of_an_older_breakdown_waits_for_nobody
# FLY13 the owner is asked for a fingerprint for one that cannot be accepted
ka '    if let Some(r) = db.proposable_now(&q.parent).map_err(read_failed)? {' \
   '    if let Some(r) = None::<FlowRefused> {' \
   a_proposal_of_an_older_breakdown_waits_for_nobody
# FLY14 a needed task not begun is passed over, and what it is under taken as empty
kn '            any = true;' \
   '            if s.kind.is_none() { continue; } any = true;' \
   a_needed_task_by_hand_not_begun_is_waited_for
# FLY15 the next task is one under another major item
python3 -I scripts/knife.py crates/aibd/src/dev_flow_lookback.rs \
   '    for t in tasks_under(&layers, &main.id) {' \
   '    for t in layers.tasks().filter(|_| !main.id.is_empty()) {' \
   --expect-fail a_lookback_keeps_to_the_major_item_of_the_task \
   -- cargo test -p aibd --locked --lib dev_flow_split::tests::

# FLY21 (aeb5c on 690b3721f M1) what waits under an item put aside waits for the person
kw '    let running = rows.iter().filter(|r| r.state == STATE_RUNNING);' \
   '    let running = rows.iter().filter(|r| r.state != crate::dev_flow_board::STATE_DONE);' \
   a_proposal_under_a_small_item_put_aside_waits_for_nobody
# FLY22 (M1) it is refused only after the fingerprint
ka '    if let Some(r) = db.proposable_now(&q.parent).map_err(read_failed)? {' \
   '    if let Some(r) = db.proposable_now(&q.parent).map_err(read_failed)?.filter(|r| matches!(r, FlowRefused::NotCurrent)) {' \
   a_proposal_under_a_small_item_put_aside_waits_for_nobody
# FLY23 (L2) what was proposed again is still listed
kb '        stale(&t.items, q) && proposals[n + 1..].iter().any(|x| x.name == q.name)' \
   '        stale(&t.items, q) && proposals[n + 1..].is_empty() && q.name.is_empty()' \
   a_proposal_of_an_older_breakdown_waits_for_nobody
# FLY24 (18992 L2) the empty small item is not named
kb '        row.empty = empty;' \
   '        row.empty = empty; row.empty.clear();' \
   the_row_above_names_the_small_item_still_empty
# FLY25 one put aside is named too
kb '        let open = !m.task && m.state == STATE_RUNNING;' \
   '        let open = !m.task && m.state != STATE_DONE;' \
   the_row_above_names_the_small_item_still_empty
# FLY30 (18992 on fda665d43 L1) only an empty small item is named, not a main item
kb '        let open = !m.task && m.state == STATE_RUNNING;' \
   '        let open = !m.task && m.state == STATE_RUNNING && m.layer == Some(Layer::Minor);' \
   the_row_above_names_the_small_item_still_empty
# FLY26 (N1) the small items of a tree by hand are taken for a breakdown's
kl '        self.broken.contains(&i.project) && self.layer(i) == Some(Layer::Minor)' \
   '        self.layer(i) == Some(Layer::Minor)' \
   a_task_has_nothing_under_it_and_is_at_the_task_layer_of_a_broken_down_tree

# ---- the page (apps/web/test/ws-static.test.cjs, devflow_layer_* / devflow_old_proposal_*) ----
# FLY16 a row with no layer is given one
kp "const layerWord = (it) => (own(LAYER, it.layer) ? W[LAYER[it.layer]] : '');" \
   "const layerWord = (it) => (own(LAYER, it.layer) ? W[LAYER[it.layer]] : W['lv' + it.level]);"
# FLY17 「移到…」 is offered in a broken-down tree, where AIB refuses it
kp "if (!brokenDown()) bar.appendChild(moveSelect(it));" "bar.appendChild(moveSelect(it));"
# FLY18 a task of a broken-down tree takes one under it
kp "(brokenDown() ? 'task' : 'subtask')" "'subtask'"
# FLY19 what was proposed before the breakdown is not shown: gone with no word
kp "if (q && q.stale === true) list.appendChild(oldProposal(q));" ";"
# FLY27 the small item still empty is not said on the page
kp "if (Array.isArray(r.empty) && r.empty.length) li" "if (false) li"
# FLY28 one put aside has no words of its own
kp "item_done: 'q_item_done', item_deferred: 'q_deferred', " "item_done: 'q_item_done', "
# FLY28a (3.3.6, 001c4's long walk) nor when it is 不對 that is refused
kp "item_deferred: 'a_deferred', " ""
# FLY29 the list of progress has what is put aside above it
kp "if (c.task === true && !c.put_aside) out.push(c);" "if (c.task === true && !c.skip_at) out.push(c);"
# FLY31 a small item skipped is told to be brought back, which nothing does
kp "already_skipped: 'q_skipped', " "already_skipped: 'q_deferred', "
# FLY32 the wait for a task that has passed already is said as a wait
kp "r && r.lit === true ? W.m_lacks : W.m_waits" "W.m_waits"
# FLY20 the card names the layer by the level of a broken-down tree
python3 -I scripts/knife.py apps/web/dist/dev-flow-card.js \
   "has(LV, c.layer) ? W[LV[c.layer]] : ''" "W.lv_minor" \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser

# FLY0 the control: a change to a comment only must leave every test of it green (R18)
python3 -I - crates/aib-store/src/flow/layers.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// What an item is in its tree."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FLY0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aib-store", "--locked", "--lib",
                        "flow::layers::tests::"], capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines()
          if ln.startswith("test flow::layers::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 3
print(f"KNIFE FLY0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
