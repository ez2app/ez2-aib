#!/usr/bin/env bash
# aib-knives: os=unix
# CA1–CA6 (6770f 12-04 PLAN-consent-agent-after-reboot; 3e53b r4 條件四刀 + ebab8 13:50 知會卡):
# the owner-approval agent page.ez2.aib-consent is there after a restart; aibd writes its plist
# only with Andy's switch, never while an approval runs, reads launchd back, never a foreign
# label; a reload is told once on the page.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ca() { python3 -I scripts/knife.py crates/aibd/src/consent_agent.rs "$1" "$2" \
  --expect-fail "consent_agent::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_agent::tests::$3"; }
# CA1 not loaded, switch off: the plist is still rewritten (D2 without Andy's switch)
ca '    if let Some(aib) = aib.filter(|_| reload && !tried && !busy(&st, &cdir)) {' \
   '    if let Some(aib) = aib.filter(|_| (reload || !is_loaded) && !tried && !busy(&st, &cdir)) {' \
   not_loaded_without_the_switch_is_a_card_and_no_bootstrap
# CA2 busy (a pid, a waiting request) is not looked at: the agent is swapped mid-approval
ca '    if let Some(aib) = aib.filter(|_| reload && !tried && !busy(&st, &cdir)) {' \
   '    if let Some(aib) = aib.filter(|_| reload && !tried && (true || !busy(&st, &cdir))) {' \
   an_agent_with_a_pid_or_a_waiting_request_is_not_touched
# CA3 busy is not looked at again right before the agent is taken out (3e53b L1)
ca '        if is_loaded && busy(&loaded(&l.print(LABEL)), &cdir) {' \
   '        if is_loaded && false && busy(&loaded(&l.print(LABEL)), &cdir) {' \
   a_run_that_starts_between_the_looks_is_not_taken_out
# CA4 the swap is not read back (bootstrap rc 0 taken for loaded)
ca '            if back.ok() && up.ok() && matches!(loaded(&l.print(LABEL)), Loaded::Yes { .. }) {' \
   '            if back.ok() && up.ok() {' \
   a_bootstrap_that_loads_nothing_is_not_taken_for_loaded
# CA5 the reload is not read back
ca '    if up.ok() && matches!(loaded(&l.print(LABEL)), Loaded::Yes { .. }) {' \
   '    if up.ok() {' \
   a_bootstrap_that_loads_nothing_is_not_taken_for_loaded
# CA6 the label is not checked: another agent's plist is taken for ours
ca '    let form = if label != LABEL {' \
   '    let form = if false && label != LABEL {' \
   another_label_or_program_is_foreign
# CA7 a reload leaves no note on the page (Andy 13:49 D1:頁面告訴一次)
ca '    if *now != Now::Reloaded {' \
   '    if *now != Now::Reloaded || true {' \
   a_reload_leaves_one_note_with_the_full_local_time
