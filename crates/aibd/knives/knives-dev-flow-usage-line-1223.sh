#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow, 用量 of a project (crates/aib-store/src/flow.rs, crates/aibd/src/dev_flow_four.rs,
# 2026-12-23): it said 0 while its AIs had written for hours. A count that is not taken and a 0
# where nothing is known are both held, and so is the limit that rests on it.
# Each knife breaks one protection and must turn its own test red. Run from the repo root.
set -euo pipefail
umask 022
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" \
         --expect-fail a_projects_usage_is_what_its_turns_took \
         -- cargo test -p aib-store --locked --lib a_projects_usage_is_what_its_turns_took; }
ku() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_four.rs "$1" "$2" \
         --expect-fail a_projects_usage_line_counts_its_turns \
         -- cargo test -p aibd --locked --lib a_projects_usage_line_counts_its_turns; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow-four.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# DUL1 what the turns took is not in the project's count (as it was)
ks 'FROM round_shares s JOIN items i ON i.id = s.item WHERE i.project = ?1)",' \
   'FROM round_shares s JOIN items i ON i.id = s.item WHERE i.project = ?1 AND 0)",'
# DUL2 what is read again from the cache is in it
ks '              + (SELECT COALESCE(SUM(s.output + s.fresh), 0)' \
   '              + (SELECT COALESCE(SUM(s.output + s.fresh + s.reread), 0)'
# DUL3 a turn that told no number is taken for a number
ks '             OR EXISTS (SELECT 1 FROM shares WHERE n IS NOT NULL),' \
   '             OR EXISTS (SELECT 1 FROM shares WHERE n IS NOT NULL OR 1),'
# DUL4 an AI that told none is not said to be missing
ks '             OR EXISTS (SELECT 1 FROM worked WHERE seat NOT IN (SELECT seat FROM shares))",' \
   '             OR EXISTS (SELECT 1 FROM worked WHERE seat NOT IN (SELECT seat FROM shares) AND 0)",'
# DUL5 the reminder comes at every turn
ks '    if latest_wait_in(tx, &p.id, &key)?.is_some() {' \
   '    if false && latest_wait_in(tx, &p.id, &key)?.is_some() {'
# DUL6 not known is told as 0
ku '        "used_milli": known.any.then_some(used),' '        "used_milli": Some(used),'
# DUL7 the other way: a number told is not said
ku '        "used_milli": known.any.then_some(used),' '        "used_milli": (known.any && known.all).then_some(used),'
# DUL8 more than it says, and it does not say so
ku '        "more": known.any && !known.all,' '        "more": known.any && known.all,'
# DUL9 a turn that nears the limit reminds nobody
python3 -I scripts/knife.py crates/aibd/src/dev_flow_usage.rs \
  '        crate::dev_flow_four::remind_80(db, &e.store, &project, &e.end_at);' '' \
  --expect-fail a_projects_usage_line_counts_its_turns \
  -- cargo test -p aibd --locked --lib a_projects_usage_line_counts_its_turns
# DUL10 the page writes a 0 for not known
kp "const known = typeof u.used_milli === 'number';" "const known = typeof u.used_milli !== 'string';"
# DUL11 the page does not hear that a turn ended
kp "'dev_flow.step.moved', 'dev_flow.round.ended'];" "'dev_flow.step.moved'];"

# DUL0 the control: a change to a comment only must leave these tests green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DUL0 \
  --mark crates/aibd/src/dev_flow_four.rs '/// told none, so there is more than it says.' \
  --run 'test dev_flow_api::tests::usage::a_projects_usage_line_counts_its_turns=1' \
  -- cargo test -p aibd --locked --lib a_projects_usage_line_counts_its_turns
