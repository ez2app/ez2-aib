#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# LR1-LR10 (6770f 12-06, PLAN-host-login-gate-6770f-1205 r1 part e; GAP-host-manage-GA-08de5-1205 判準 1-5): every rule of
# `aib-cloud-host login-gate report` that keeps the gate from enforce is bitten by its own test.
# Each knife must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
lr() { python3 -I scripts/knife.py crates/aib-cloud-host/src/logingatereport.rs "$1" "$2" \
         --expect-fail "logingatereport::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "logingatereport::tests::$3"; }
# LR1 a login around the gate (sshd counted more) is not red
lr 'if accepted != lines {' 'if false && accepted != lines {' a_login_around_the_gate_is_red
# LR2 a red gate line is not red
lr 'if !red_reasons.is_empty() {' 'if false && !red_reasons.is_empty() {' a_red_line_is_red
# LR3 a root key that does not run through the gate is not red
lr 'if keys_around > 0 {' 'if false && keys_around > 0 {' a_key_around_the_gate_is_red
# LR4 a gate line spilled to the journal keeps its own color
lr 'let color = if spill { "red" }' 'let color = if false && spill { "red" }' a_spilled_line_is_red_whatever_its_color
# LR5 a yellow line does not keep it from enforce
lr 'let ready = !red && !yellow &&' 'let ready = !red && (true || !yellow) &&' a_yellow_line_keeps_it_from_enforce
# LR6 fewer than ten greens is ready
lr '&& green >= GREEN_MIN &&' '&& (true || green >= GREEN_MIN) &&' too_few_greens_or_a_missing_kind_is_not_ready
# LR7 greens of one kind only is ready
lr 'green >= GREEN_MIN && kinds_ok;' 'green >= GREEN_MIN && (true || kinds_ok);' too_few_greens_or_a_missing_kind_is_not_ready
# LR8 lines before the window are counted
lr '.filter(|(g, _)| g.at >= since)' '.filter(|(g, _)| g.at >= since || true)' lines_before_the_window_are_not_counted
# LR9 any command= option counts as the gate
lr '.any(|o| o == &format!("command=\"{GATE_BIN}\""));' '.any(|o| o.starts_with("command="));' \
   authorized_keys_lines_show_the_gate_and_never_the_key
# LR10 a non-root login counts as a root login
lr 'nth(3) == Some("root")' 'nth(3).is_some()' the_journal_counts_root_logins_and_spilled_gate_lines
echo "knives-cloud-host-lgreport-6770f: all 10 bit"
