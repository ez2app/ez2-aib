#!/usr/bin/env bash
# aib-knives: os=unix
# The daily cap of a paid API bot (Andy 12-22, crates/aibd/src/bot/day_cap.rs and its check in
# bot/api_pass.rs): at most the plugin page's number of letters in 24 hours, the count kept in
# aibd's data folder across a restart, a record that does not read sends nothing, a letter at the
# cap waits and the conversation is told (never dropped), and 「長時間不限制」 does not lift it.
# Each rule broken turns its test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# BDC1 (one letter more than the cap goes)
python3 -I scripts/knife.py crates/aibd/src/bot/day_cap.rs \
  '        !self.broken && self.count(bot, now) < per_day as usize' \
  '        !self.broken && self.count(bot, now) <= per_day as usize' \
  --expect-fail 'bot::day_cap::tests::the_window_is_24_hours_and_kept_on_disk' \
  -- cargo test -p aibd --locked --lib 'bot::day_cap::tests::the_window_is_24_hours_and_kept_on_disk'
# BDC2 (a record that does not read lets letters go: fail open)
python3 -I scripts/knife.py crates/aibd/src/bot/day_cap.rs \
  '        !self.broken && self.count(bot, now) < per_day as usize' \
  '        self.count(bot, now) < per_day as usize' \
  --expect-fail 'bot::day_cap::tests::a_record_that_does_not_read_sends_nothing' \
  -- cargo test -p aibd --locked --lib 'bot::day_cap::tests::a_record_that_does_not_read_sends_nothing'
# BDC3 (the API pass does not look at the daily cap)
python3 -I scripts/knife.py crates/aibd/src/bot/api_pass.rs \
  '            if !day.may_send(cap.id, per_day, now) {' \
  '            if !day.may_send(cap.id, per_day, now) && now < 0 {' \
  --expect-fail 'bot::api_pass::tests::at_the_daily_cap_a_letter_waits_and_is_told' \
  -- cargo test -p aibd --locked --lib 'bot::api_pass::tests::at_the_daily_cap_a_letter_waits_and_is_told'
# BDC4 (a letter at the cap is closed as not sent: dropped)
python3 -I scripts/knife.py crates/aibd/src/bot/api_pass.rs \
  '                    &crate::bot::day_cap::cap_line(cap, per_day, wait),' \
  '                    &{ rows.answered(&seat, &w.id, NOT_SENT); crate::bot::day_cap::cap_line(cap, per_day, wait) },' \
  --expect-fail 'bot::api_pass::tests::at_the_daily_cap_a_letter_waits_and_is_told' \
  -- cargo test -p aibd --locked --lib 'bot::api_pass::tests::at_the_daily_cap_a_letter_waits_and_is_told'
# BDC5 (「長時間不限制」 lifts the daily cap)
python3 -I scripts/knife.py crates/aibd/src/bot/api_pass.rs \
  '            if !day.may_send(cap.id, per_day, now) {' \
  '            if !day.may_send(cap.id, per_day, now) && !crate::bot::long_run::is_on(&rows.shared_settings().unwrap_or_default()["values"], cap.id) {' \
  --expect-fail 'bot::api_pass::tests::the_long_run_switch_does_not_lift_the_daily_cap' \
  -- cargo test -p aibd --locked --lib 'bot::api_pass::tests::the_long_run_switch_does_not_lift_the_daily_cap'
# BDC6 (the count is not kept on disk: a restart starts the day over)
python3 -I scripts/knife.py crates/aibd/src/bot/api_pass.rs \
  '    if day_changed {' \
  '    if day_changed && carry.day_dir.is_none() {' \
  --expect-fail 'bot::api_pass::tests::the_daily_count_is_kept_on_disk_for_a_restart' \
  -- cargo test -p aibd --locked --lib 'bot::api_pass::tests::the_daily_count_is_kept_on_disk_for_a_restart'
# BDC0 control: a word after a comment changes nothing; every test above stays green
cargo run -q --locked -p aib-xtask -- knife-control --name BDC0 \
  --mark crates/aibd/src/bot/api_pass.rs "            // the daily cap (Andy 12-22): at the cap the letter waits, told once, never dropped" \
  --named 'bot::day_cap::tests::the_window_is_24_hours_and_kept_on_disk' \
  --named 'bot::day_cap::tests::a_record_that_does_not_read_sends_nothing' \
  --named 'bot::api_pass::tests::at_the_daily_cap_a_letter_waits_and_is_told' \
  --named 'bot::api_pass::tests::the_long_run_switch_does_not_lift_the_daily_cap' \
  --named 'bot::api_pass::tests::the_daily_count_is_kept_on_disk_for_a_restart' \
  -- cargo test -p aibd --locked --lib -- bot::day_cap:: bot::api_pass::
