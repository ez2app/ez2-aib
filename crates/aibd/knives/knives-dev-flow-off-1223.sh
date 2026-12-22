#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow is a plugin, on only while it is switched on (Andy 2026-12-23): with it off no
# letter of the flow's leaves, of any kind, whether it was just asked for or lay there waiting for
# its seat, and nobody else's letter is held for it. Each knife breaks one protection and must
# turn its own test red. Run from the repo root.
set -euo pipefail
umask 022
ko() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_send::tests::; }

# FO1 with the plugin off the flow's letters go
ko '    if !on && !key.starts_with(crate::dev_flow_desk::NOW_KEY_PREFIX) {' '    if false {' \
   with_the_plugin_off_no_kind_of_the_flows_letters_goes
# FO2 a call goes with the plugin off
ko '    (!on || !still(key)).then_some("call_over")' '    (!still(key)).then_some("call_over")' \
   with_the_plugin_off_no_kind_of_the_flows_letters_goes
# FO3 a call that is over goes
ko '    (!on || !still(key)).then_some("call_over")' '    (!on).then_some("call_over")' \
   with_the_plugin_off_no_kind_of_the_flows_letters_goes
# FO4 what was held is thrown away instead of waiting for the person
ko '    FLOW_OFF,' '    "plugin_off_knife",' \
   with_the_plugin_off_no_kind_of_the_flows_letters_goes
# FO5 everybody's letters are held while the plugin is off
ko '    if !by_flow(r) {' '    if false && !by_flow(r) {' \
   the_plugin_off_holds_nobody_elses_letter
# FO6 a letter just asked for goes though the plugin went off
ko '        flow_held(&shut, crate::dev_flow::plugin_on(), |_| true)' '        flow_held(&shut, true, |_| true)' \
   both_ways_out_ask_whether_the_plugin_is_on
# FO7 one that lay there goes once its seat is free
ko '                let on = crate::dev_flow::plugin_on();' '                let on = true;' \
   both_ways_out_ask_whether_the_plugin_is_on
# FO8, FO9 (page_static, needs node) an inbox shows the code of a letter held so, not why
kp() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kp app.js ", plugin_off: '專案外掛關著,沒送出'" ''
kp ws.js ", plugin_off: '專案外掛關著,沒送出'" ''

# FO0 the control: a change to a comment only must leave the tests green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name FO0 \
  --mark crates/aibd/src/seat_send.rs "/// The code of a letter of the flow's not written because the plugin is off." \
  --run 'test seat_send::tests::the_plugin_off_holds_nobody_elses_letter=1' \
  -- cargo test -p aibd --locked --lib seat_send::tests::the_plugin_off_holds_nobody_elses_letter
