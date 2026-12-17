#!/usr/bin/env bash
# aib-knives: os=unix
# HL1–HL8 (18992 12-17; 9ad07 SPEC-hostbar-look-9ad07-1217, Andy approved): the host row's look
# is its own page_prefs name `hostbar_look` (going back a version keeps `hostbar` saving), every
# key there, each in its bounds. (aib-host's display settings: knives-hostbar-look-settings-18992.sh)
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
hl() { python3 -I scripts/knife.py crates/aibd/src/page_prefs.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "page_prefs::tests::$3"; }
# HL1 a number past its bound is kept
hl '        if !o[k].as_u64().is_some_and(|n| (lo..=hi).contains(&n)) {' \
   '        if !o[k].as_u64().is_some_and(|n| (lo..=hi + 1).contains(&n)) {' \
   the_host_row_look_takes_its_own_shape_only
# HL2 zoom stops at 220 (the spec's earlier bound), so 320 is refused. The anchor starts at the
# line break so it is LOOK_INTS's row, not the test's own copy of the spec (indented deeper).
hl $'\n    ("zoom", 100, 320),' $'\n    ("zoom", 100, 220),' \
   the_host_row_look_takes_its_own_shape_only
# HL3 a pos other than l / c / r is kept
hl '    if !matches!(o["pos"].as_str(), Some("l" | "c" | "r")) {' \
   '    if !matches!(o["pos"].as_str(), Some("l" | "c" | "r" | "x")) {' \
   the_host_row_look_takes_its_own_shape_only
# HL4 a lean other than l / n / r is kept
hl '    if !matches!(o["lean"].as_str(), Some("l" | "n" | "r")) {' \
   '    if !matches!(o["lean"].as_str(), Some("l" | "n" | "r" | "c")) {' \
   the_host_row_look_takes_its_own_shape_only
# HL5 a sofa that is not true / false is kept
hl '    if !o["sofa"].is_boolean() {' '    if !o["sofa"].is_boolean() && !o["sofa"].is_string() {' \
   the_host_row_look_takes_its_own_shape_only
# HL6 a colour in upper case is kept
hl "                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))" \
   '                .all(|b| b.is_ascii_hexdigit()))' \
   the_host_row_look_takes_its_own_shape_only
# HL7 a colour of five digits is kept
hl '        || (c.len() == 7' '        || (c.len() >= 6' \
   the_host_row_look_takes_its_own_shape_only
# HL8 hostbar_look is not a name kept here (the page cannot save it)
hl '    HOSTBAR_LOOK,' '    PINS_AI,' \
   the_look_is_its_own_name_so_an_older_hostbar_still_saves
