#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.3.2, the card of an item (做法 r3 §3; crates/aibd/src/dev_flow_card.rs). Each
# knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the named
# test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-misdo-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_card.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::card::; }
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_card.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::a_task_card_; }

# FCD1 a part with nothing to say is an empty one
kc '    if !empty {' \
   '    if !empty || x.is_array() {' \
   a_part_with_nothing_to_say_is_not_in_the_card
# FCD2 a running cell has a length
kc '        let ms = s.ms.unwrap_or(0);' \
   '        let ms = s.ms.unwrap_or(1);' \
   a_cell_says_how_long_it_was_worked_and_a_running_one_since_when
# FCD3 a running cell does not say since when
kc '            if s.end_at.is_none() {' \
   '            if false && s.end_at.is_none() {' \
   a_cell_says_how_long_it_was_worked_and_a_running_one_since_when
# FCD4 a step on is taken for one back
kc '(Some(from), Some(to)) => to < from,' \
   '(Some(from), Some(to)) => to != from,' \
   what_was_sent_back_is_counted_where_it_went
# FCD5 the tasks beside it are counted
kc '        .filter(|r| is_under(&by_id, r.item, &item.id))' \
   '        .filter(|r| true || is_under(&by_id, r.item, &item.id))' \
   an_item_above_says_where_the_tasks_under_it_stand
# FCD6 the number counts what is beside another
kc 'x.parent == i.parent && x.ord < i.ord' \
   'x.ord < i.ord || x.level < i.level' \
   an_item_above_says_where_the_tasks_under_it_stand
# FCD7 the words of the item above are said as its own
ks 'json!(from.id != item.id)' \
   'json!(false && from.id != item.id)' \
   a_task_card_has_the_words_of_the_item_above_it
# FCD8 every row of the draft is shown
ks 'all.iter().find(|r| r["point"] == id.as_str())' \
   'all.iter().find(|r| r["point"] != id.as_str())' \
   a_task_card_has_the_words_of_the_item_above_it
# FCD9 the estimate does not say that some tasks have none
ks '    if est.is_some() && missing > 0 {' \
   '    if est.is_some() && missing > 9 {' \
   a_task_card_has_the_words_of_the_item_above_it
# FCD0 the control: a change to a comment only must leave every test of it green (R18)
python3 -I - crates/aibd/src/dev_flow_card.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// What spans add up to, each kind its own;"
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FCD0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::card::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines()
          if ln.startswith("test dev_flow_api::tests::card::") and ln.rstrip().endswith(" ok"))
ok = p.returncode == 0 and ran >= 5
print(f"KNIFE FCD0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
