#!/usr/bin/env bash
# aib-knives: os=unix
# The loop guard (Andy 12-20, BOT 串接 batches 6-9 integration; crates/aibd/src/bot/loop_guard.rs
# and the three ways a bot's reply comes back: the GitHub mailbox in duet_mailbox.rs, an API in
# bot/api_pass.rs, both through bot/held.rs, the Codex desktop app in bot/codex_pass.rs): a paused bot seat is sent nothing,
# a reply in a looping thread pauses the seat and says so, a pause file that does not read holds
# every seat, and after the person's 「繼續」 only what was said after it counts. Each rule broken
# turns its test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# BLG1 (the mailbox sends to a paused seat)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  '        if rows.paused(&seat) {' \
  '        if rows.paused(&seat) && seat.is_empty() {' \
  --expect-fail 'duet_mailbox::tests::a_paused_bot_seat_is_sent_nothing_by_the_mailbox' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::a_paused_bot_seat_is_sent_nothing_by_the_mailbox'
# BLG2 (a reply that came back by the mailbox is not looked at by the loop guard)
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  '    let paused = l.answer && guard_after_reply(rows, &l.seat, &l.thread, l.post_id.as_deref(), now);' \
  '    let paused = l.answer && now < 0 && guard_after_reply(rows, &l.seat, &l.thread, l.post_id.as_deref(), now);' \
  --expect-fail 'duet_mailbox::tests::a_looping_reply_by_the_mailbox_pauses_the_seat' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::a_looping_reply_by_the_mailbox_pauses_the_seat'
# BLG3 (an API sends to a paused seat)
python3 -I scripts/knife.py crates/aibd/src/bot/api_pass.rs \
  '        if rows.paused(&seat) {' \
  '        if rows.paused(&seat) && seat.is_empty() {' \
  --expect-fail 'bot::api_pass::tests::a_paused_api_seat_is_sent_nothing' \
  -- cargo test -p aibd --locked --lib 'bot::api_pass::tests::a_paused_api_seat_is_sent_nothing'
# BLG4 (an API's answer is not looked at by the loop guard)
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  '    let paused = l.answer && guard_after_reply(rows, &l.seat, &l.thread, l.post_id.as_deref(), now);' \
  '    let paused = l.answer && now < 0 && guard_after_reply(rows, &l.seat, &l.thread, l.post_id.as_deref(), now);' \
  --expect-fail 'bot::api_pass::tests::a_looping_api_answer_pauses_the_seat' \
  -- cargo test -p aibd --locked --lib 'bot::api_pass::tests::a_looping_api_answer_pauses_the_seat'
# BLG5 (the Codex desktop app gets letters queued for a paused seat)
python3 -I scripts/knife.py crates/aibd/src/bot/codex_pass.rs \
  '        if rows.paused(seat) {' \
  '        if rows.paused(seat) && seat.is_empty() {' \
  --expect-fail 'bot::codex_pass::tests::a_paused_dots_seat_gets_nothing_queued' \
  -- cargo test -p aibd --locked --lib 'bot::codex_pass::tests::a_paused_dots_seat_gets_nothing_queued'
# BLG6 (the desktop app's reply is not looked at by the loop guard)
python3 -I scripts/knife.py crates/aibd/src/bot/codex_pass.rs \
  '                    guard_after_reply(rows, &p.seat, &p.thread, p.post_id.as_deref(), now);' \
  '                    let _ = now < 0 && guard_after_reply(rows, &p.seat, &p.thread, p.post_id.as_deref(), now);' \
  --expect-fail 'bot::codex_pass::tests::a_looping_dots_reply_pauses_the_seat' \
  -- cargo test -p aibd --locked --lib 'bot::codex_pass::tests::a_looping_dots_reply_pauses_the_seat'
# BLG7 (a long run of bot turns is not a loop)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '    if run.len() >= RUN {' \
  '    if run.len() > RUN {' \
  --expect-fail 'bot::loop_guard::tests::a_long_run_or_a_fast_burst_of_bots_is_a_loop' \
  -- cargo test -p aibd --locked --lib 'bot::loop_guard::tests::a_long_run_or_a_fast_burst_of_bots_is_a_loop'
# BLG8 (a pause file that does not read lets every seat send: fail open)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '        self.broken || self.seats.contains_key(seat)' \
  '        self.seats.contains_key(seat)' \
  --expect-fail 'bot::loop_guard::tests::a_broken_pause_file_holds_every_seat' \
  -- cargo test -p aibd --locked --lib 'bot::loop_guard::tests::a_broken_pause_file_holds_every_seat'
# BLG9 (the turns the person already looked at pause the seat again after 「繼續」)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '    let fresh: Vec<Turn> = turns.iter().copied().filter(|t| t.at > after).collect();' \
  '    let fresh: Vec<Turn> = turns.iter().copied().filter(|t| t.at > after || t.from_bot).collect();' \
  --expect-fail 'bot::loop_guard::tests::after_the_persons_resume_only_new_turns_count' \
  -- cargo test -p aibd --locked --lib 'bot::loop_guard::tests::after_the_persons_resume_only_new_turns_count'
# BLG10 (Muse's inbox takes a letter for a paused seat)
python3 -I scripts/knife.py crates/aibd/src/bot/local_folder.rs \
  '    if super::loop_guard::Paused::load(data).is_paused(seat) {' \
  '    if super::loop_guard::Paused::load(data).is_paused(seat) && seat.is_empty() {' \
  --expect-fail 'bot::local_folder::tests::the_long_run_switch_lifts_only_the_hourly_cap' \
  -- cargo test -p aibd --locked --lib 'bot::local_folder::tests::the_long_run_switch_lifts_only_the_hourly_cap'
# BLG11 (a 「繼續」 names something that is not a seat id)
python3 -I scripts/knife.py crates/aibd/src/bot/local_folder.rs \
  '    s.strip_prefix("seat_").is_some_and(|r| {' \
  '    s.strip_prefix("").is_some_and(|r| {' \
  --expect-fail 'bot::connect::tests::only_seat_ids_are_resumed' \
  -- cargo test -p aibd --locked --lib 'bot::connect::tests::only_seat_ids_are_resumed'
# BLG12 (an AI seat's post counts as a person's: a Claude seat and a bot answer each other forever)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '        from_bot: sender_kind != Some("human"),' \
  '        from_bot: sender_kind != Some("human") && sender_kind != Some("seat"),' \
  --expect-fail 'bot::loop_guard::tests::only_a_persons_post_breaks_a_run' \
  -- cargo test -p aibd --locked --lib 'bot::loop_guard::tests::only_a_persons_post_breaks_a_run'
# BLG13 (「全不設限」 written in the data folder lifts the loop guard)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '    if p.is_paused(seat) {' \
  '    if p.is_paused(seat) || data.join(crate::talk_limit::FILE).exists() {' \
  --expect-fail 'bot::loop_guard::tests::no_limits_and_the_long_run_switch_do_not_lift_the_guard' \
  -- cargo test -p aibd --locked --lib 'bot::loop_guard::tests::no_limits_and_the_long_run_switch_do_not_lift_the_guard'
# BLG0 control: a word after a comment changes nothing; every test above stays green
cargo run -q --locked -p aib-xtask -- knife-control --name BLG0 \
  --mark crates/aibd/src/bot/api_pass.rs "        // paused by the loop guard: its letters wait until the person's 「繼續」" \
  --named 'duet_mailbox::tests::a_paused_bot_seat_is_sent_nothing_by_the_mailbox' \
  --named 'duet_mailbox::tests::a_looping_reply_by_the_mailbox_pauses_the_seat' \
  --named 'bot::api_pass::tests::a_paused_api_seat_is_sent_nothing' \
  --named 'bot::api_pass::tests::a_looping_api_answer_pauses_the_seat' \
  --named 'bot::codex_pass::tests::a_paused_dots_seat_gets_nothing_queued' \
  --named 'bot::codex_pass::tests::a_looping_dots_reply_pauses_the_seat' \
  --named 'bot::loop_guard::tests::a_long_run_or_a_fast_burst_of_bots_is_a_loop' \
  --named 'bot::loop_guard::tests::a_broken_pause_file_holds_every_seat' \
  --named 'bot::loop_guard::tests::after_the_persons_resume_only_new_turns_count' \
  --named 'bot::local_folder::tests::the_long_run_switch_lifts_only_the_hourly_cap' \
  --named 'bot::connect::tests::only_seat_ids_are_resumed' \
  --named 'bot::loop_guard::tests::only_a_persons_post_breaks_a_run' \
  --named 'bot::loop_guard::tests::no_limits_and_the_long_run_switch_do_not_lift_the_guard' \
  -- cargo test -p aibd --locked --lib -- bot:: duet_mailbox::
