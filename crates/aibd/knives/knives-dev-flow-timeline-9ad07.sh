#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.3.3, the 紀錄 of an item (做法 r3 §4; crates/aibd/src/dev_flow_timeline.rs). Each
# knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the named
# test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-misdo-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kl() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_timeline.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::timeline::; }
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_timeline.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }

# FTL1 a 不對 is shown as a 對
kl '        match db.sendback(&t.id)? {' \
   '        match db.sendback(&t.id)?.filter(|_| false) {' \
   each_thing_is_one_line_of_one_kind
# FTL2 the counts are of the kind asked alone
kl '    for l in &all {' \
   '    for l in all.iter().filter(|l| ask.kind.is_none_or(|k| k == l.kind)) {' \
   each_thing_is_one_line_of_one_kind
# FTL3 what is under an item is left out
kl '        if i.parent.as_deref().is_some_and(|p| out.contains(p)) {' \
   '        if false && i.parent.as_deref().is_some_and(|p| out.contains(p)) {' \
   an_item_above_has_what_is_under_it_and_not_what_is_beside
# FTL4 another item's council is shown
kl '        if !ids.contains(&c.council.item) {' \
   '        if false && !ids.contains(&c.council.item) {' \
   an_item_above_has_what_is_under_it_and_not_what_is_beside
# FTL5 the next page begins with the line the one before ended with
kl 'l.place() < (at.as_str(), id.as_str())' \
   'l.place() <= (at.as_str(), id.as_str())' \
   the_pages_go_on_where_the_one_before_ended
# FTL6 the oldest first
kl '    out.sort_by(|a, b| b.place().cmp(&a.place()));' \
   '    out.sort_by(|a, b| a.place().cmp(&b.place()));' \
   the_pages_go_on_where_the_one_before_ended
# FTL7 a query of another name is let be
kl '            _ => return Err(bad("unknown_field", "it takes kind and before")),' \
   '            _ => {}' \
   what_is_not_a_timeline_read_is_refused
# FTL8 a council that ended with no conclusion is still open
kl '        if let Some(m) = c.mark("", kind) {' \
   '        if let Some(m) = c.mark("-", kind) {' \
   a_council_that_ended_with_no_conclusion_and_a_note_are_lines_too
# FTL9 the same words once for each item that names them
ks 'if !names.iter().any(|(had, _)| *had == p) {' \
   'if !names.iter().any(|(had, _)| *had == p && p.is_empty()) {' \
   the_timeline_has_the_words_and_the_agreed_draft_once
# FTL10 an item of the breakdown before has a timeline
ks '    if !view.items.iter().any(|i| i.id == item.id) {' \
   '    if false && !view.items.iter().any(|i| i.id == item.id) {' \
   an_item_of_the_breakdown_before_has_no_card_and_no_timeline
# FTL0 the control: a change to a comment only must leave every test of it green (R18)
python3 -I - crates/aibd/src/dev_flow_timeline.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// How many lines a page has."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FTL0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::timeline::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines()
          if ln.startswith("test dev_flow_api::tests::timeline::") and ln.rstrip().endswith(" ok"))
ok = p.returncode == 0 and ran >= 4
print(f"KNIFE FTL0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
