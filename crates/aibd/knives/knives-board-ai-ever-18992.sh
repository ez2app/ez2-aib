#!/usr/bin/env bash
# aib-knives: os=any
# AE1–AE4 (18992 12-15; 9ad07 for 39ac5 r40): the board's ai_ever names every AI that ever filed a
# ticket on that project, once each, the latest first, never the person, never another project's.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aib-store/src/flow.rs
B=crates/aibd/src/dev_flow_board.rs
# the test names written out: the knife contract reads only $1..$9
ever_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail dev_flow_api::tests::the_board_names_every_ai_that_worked_on_a_project_latest_first \
  -- cargo test -p aibd --locked --lib dev_flow_api::tests::the_board_names_every_ai_that_worked_on_a_project_latest_first; }
# AE1 the person named an AI (reason: ai_ever)
ever_ crates/aib-store/src/flow.rs '            "SELECT who, MAX(at) AS last FROM tickets WHERE project = ?1 AND who != ?2' '            "SELECT who, MAX(at) AS last FROM tickets WHERE project = ?1 AND (who != ?2 OR ?2 = ?2)'
# AE2 the oldest first (reason: ai_ever)
ever_ crates/aib-store/src/flow.rs '             GROUP BY who ORDER BY last DESC, who",' '             GROUP BY who ORDER BY last ASC, who",'
# AE3 another project's AI named (reason: other_projects_ai)
ever_ crates/aib-store/src/flow.rs '            "SELECT who, MAX(at) AS last FROM tickets WHERE project = ?1 AND who != ?2' '            "SELECT who, MAX(at) AS last FROM tickets WHERE (project = ?1 OR ?1 != '"''"') AND who != ?2'
# AE4 not on the board (reason: no_ai_ever)
ever_ crates/aibd/src/dev_flow_board.rs '    v["ai_ever"] = json!(ever);' '    v["ai_ever_x"] = json!(ever);'
