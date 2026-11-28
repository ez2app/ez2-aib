#!/usr/bin/env bash
# aib-knives: os=any
# RH1–RH12 (6770f 11-28, DESIGN-host-steps-6770f-1128 r1 B2, IFACE-host-reach r1; Andy 21:38 「這些要完成」):
# 「AIB 連得上那台」is a read-only check of aibd's pinned test machines through the delegate key's ssh;
# only the gate's exact answer is reached, nothing is said without the key, what is kept follows the
# list as it is (pin), an odd answer keeps a length and a hash only, a missing key and a missing ssh
# are told apart, the guide's step is what was kept, and only the built-in page of this pairing asks. Each knife breaks one rule and turns its test red; all
# run on a fake link (no machine is reached). Run from the repo root.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
# knife-anchors reads only $1..$9 of a function: one wrapper per file
hr() { python3 -I scripts/knife.py crates/aibd/src/host_reach.rs "$1" "$2" --expect-fail "host_reach::tests::$3" \
  -- cargo test -p aibd --locked --lib "host_reach::tests::$3"; }
# RH1 any answer read as reached
hr '    if out == EXPECT {' '    if !out.is_empty() { // knife' only_the_gate_s_exact_answer_is_reached
# RH2 a machine is asked with no key
hr '            let out = if ready {' '            let out = if ready || !ready { // knife' each_machine_is_asked_the_fixed_line_only
# RH3 a machine taken off the list keeps its row
hr '    m.retain(|k, s| still_listed(listed, k, s));' '    m.retain(|k, s| still_listed(listed, k, s) || !k.is_empty()); // knife' the_kept_answers_follow_the_list
# RH4 a failed check counted as reached
hr '        .filter(|s| s.code == "ok")' '        .filter(|s| !s.code.is_empty()) // knife' the_guide_step_is_done_once_a_listed_machine_was_reached
# RH5 the guide does not read what was kept
python3 -I scripts/knife.py crates/aibd/src/guide.rs \
  '        step("host_reach", reach_done, reach_why, reach_next),' \
  '        step("host_reach", reach_done.and(Some(false)), reach_why, reach_next), // knife' \
  --expect-fail guide::tests::host_reach_is_what_the_last_check_kept \
  -- cargo test -p aibd --locked --lib guide::tests::host_reach_is_what_the_last_check_kept
# RH6 a user folder page reaches the machines (RH6–RH8 one file, one wrapper below)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if reach_as_user_page {' \
  '            if reach_as_user_page && false { // knife' \
  --expect-fail seat_input::tests::host_reach_answers_the_built_in_page_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::host_reach_answers_the_built_in_page_only
# RH7 a page carried from another pairing reaches the machines
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            let reach_as_user_page = held_as_user_page(&page).await || page.carried;' \
  '            let reach_as_user_page = held_as_user_page(&page).await || page.carried && false; // knife' \
  --expect-fail seat_input::tests::host_reach_answers_the_built_in_page_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::host_reach_answers_the_built_in_page_only
# RH8 a seat's token reaches the machines
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  "            // N-now: by \`type\` (b4297 05:24 split); anything else stays seat_send's answer" \
  '            if body.get("type").and_then(Value::as_str) == Some(crate::host_reach::KIND) { return crate::host_reach::act(&st, &body).await; } // knife' \
  --expect-fail seat_input::tests::host_reach_answers_the_built_in_page_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::host_reach_answers_the_built_in_page_only
# RH9 a machine put back under the same name keeps the old answer (f163c L1)
hr '    listed.iter().any(|(n, p)| n == name && *p == s.pin)' '    listed.iter().any(|(n, p)| n == name && (*p == s.pin || !p.is_empty())) // knife' the_guide_step_is_done_once_a_listed_machine_was_reached
# RH10 the pin leaves out the address
hr '    for part in [KIND_TEST, &h.name, &h.hostname, &port, &h.user, &h.hostkey] {' '    for part in [KIND_TEST, &h.name, &h.name, &port, &h.user, &h.hostkey] { // knife' the_pin_is_the_whole_entry
# RH11 an odd answer is hashed whole (more than its first 4 KB; 3e53b L2)
hr '    let head = &out[..out.len().min(HASHED)];' '    let head = &out[..out.len().max(HASHED.min(out.len()))]; // knife' only_the_gate_s_exact_answer_is_reached
# RH12 a missing ssh is said as a missing key (3e53b N1)
hr '        (false, false) => Some("ssh"),' '        (false, false) => Some("key"), // knife' each_machine_is_asked_the_fixed_line_only
