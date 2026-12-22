#!/usr/bin/env bash
# aib-knives: os=unix
# A bot's letters go once and their answers are not lost (BOT 串接 28): an aibd stopped, a line
# dropped or a conversation that takes no post for a while neither sends a letter twice nor loses
# its reply (crates/aibd/src/duet_mailbox.rs, bot/held.rs, bot/api_pass.rs, bot/codex_pass.rs,
# bot/transport_codex.rs), and the page's 「繼續」 is taken (bot/connect.rs). Each rule broken
# turns its test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# BNR1 (「繼續」 as the page sends it is refused)
python3 -I scripts/knife.py crates/aibd/src/bot/connect.rs \
  $'    _kind: String,\n    seat: String,' \
  '    seat: String,' \
  --expect-fail 'bot::connect::tests::a_resume_body_takes_the_seat_and_nothing_else' \
  -- cargo test -p aibd --locked --lib 'bot::connect::tests::a_resume_body_takes_the_seat_and_nothing_else'
# BNR2 (a held line is not on disk)
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  $'        l.entry(id.to_owned()).or_insert(line);\n        self.keep(&l);' \
  '        l.entry(id.to_owned()).or_insert(line);' \
  --expect-fail 'bot::held::tests::a_line_the_conversation_does_not_take_is_kept_over_a_restart_and_posted_once' \
  -- cargo test -p aibd --locked --lib 'bot::held::tests::a_line_the_conversation_does_not_take_is_kept_over_a_restart_and_posted_once'
# BNR3 (an API is asked again for an answer that is held)
python3 -I scripts/knife.py crates/aibd/src/bot/api_pass.rs \
  '            let held = rows.held();' \
  '            let held = crate::bot::held::Lines::new();' \
  --expect-fail 'bot::api_pass::tests::an_answer_the_conversation_does_not_take_is_not_asked_for_again' \
  -- cargo test -p aibd --locked --lib 'bot::api_pass::tests::an_answer_the_conversation_does_not_take_is_not_asked_for_again'
# BNR4 (the day's count is written after the answer only)
python3 -I scripts/knife.py crates/aibd/src/bot/api_pass.rs \
  '                day_changed = day.save(d).is_err();' \
  '                let _ = d;' \
  --expect-fail 'bot::api_pass::tests::the_daily_count_is_on_disk_before_the_answer' \
  -- cargo test -p aibd --locked --lib 'bot::api_pass::tests::the_daily_count_is_on_disk_before_the_answer'
# BNR5 (a post whose answer never came counts as not posted)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  '    if r == Err(crate::pr_api::OTHER) {' \
  '    if r == Err(crate::pr_api::OTHER) && id.is_empty() {' \
  --expect-fail 'duet_mailbox::tests::a_letter_whose_answer_was_lost_on_the_line_is_not_posted_again' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::a_letter_whose_answer_was_lost_on_the_line_is_not_posted_again'
# BNR6 (a letter found in the mailbox is posted again)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  '    if let Some(n) = state.mem.there.remove(id) {' \
  '    if let Some(n) = state.mem.there.remove(id).filter(|n| *n == 0) {' \
  --expect-fail 'duet_mailbox::tests::an_aibd_stopped_after_a_post_does_not_post_the_letter_again' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::an_aibd_stopped_after_a_post_does_not_post_the_letter_again'
# BNR7 (the row is marked before the state is on disk)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  $'            env.keep(state);\n            rows.delivered(&w.id);' \
  $'            rows.delivered(&w.id);\n            env.keep(state);' \
  --expect-fail 'duet_mailbox::tests::a_posted_letter_is_on_disk_before_its_row_is_marked' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::a_posted_letter_is_on_disk_before_its_row_is_marked'
# BNR8 (a reply its conversation does not take is dropped)
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  '    if rows.hold(id, line) {' \
  '    if id.is_empty() && rows.hold(id, line) {' \
  --expect-fail 'duet_mailbox::tests::a_reply_the_conversation_does_not_take_is_kept_and_posted_later' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::a_reply_the_conversation_does_not_take_is_kept_and_posted_later'
# BNR9 (a reply the ledger could not take is read past)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  '                (state.last_comment, state.since) = before;' \
  '                let _ = &before;' \
  --expect-fail 'duet_mailbox::tests::a_reply_the_ledger_could_not_take_is_read_again' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::a_reply_the_ledger_could_not_take_is_read_again'
# BNR10 (a letter whose reply is held is closed as answered before)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  '                && !held.contains_key(&id)' \
  '                && !(id.is_empty() && held.contains_key(&id))' \
  --expect-fail 'duet_mailbox::tests::a_reply_the_conversation_does_not_take_is_kept_and_posted_later' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::a_reply_the_conversation_does_not_take_is_kept_and_posted_later'
# BNR11 (the turn that answered an earlier letter answers the same words again)
python3 -I scripts/knife.py crates/aibd/src/bot/transport_codex.rs \
  '        !t.id.is_empty() && (used.contains(&t.id) ' \
  '        !t.id.is_empty() && (used.len() > 99 ' \
  --expect-fail 'bot::transport_codex::tests::the_same_words_again_wait_for_a_turn_of_their_own' \
  -- cargo test -p aibd --locked --lib 'bot::transport_codex::tests::the_same_words_again_wait_for_a_turn_of_their_own'
# BNR12 (a queued letter is marked before the record is on disk)
python3 -I scripts/knife.py crates/aibd/src/bot/codex_pass.rs \
  $'                    keep(&st);\n                    drop(st);\n                    rows.delivered(&w.id);' \
  $'                    rows.delivered(&w.id);\n                    keep(&st);\n                    drop(st);' \
  --expect-fail 'bot::codex_pass::tests::a_letter_is_on_disk_before_it_is_marked_and_an_old_answer_is_not_given_twice' \
  -- cargo test -p aibd --locked --lib 'bot::codex_pass::tests::a_letter_is_on_disk_before_it_is_marked_and_an_old_answer_is_not_given_twice'
# BNR14 (the page does not say the state file does not read)
python3 -I scripts/knife.py crates/aibd/src/bot/connect.rs \
  '            if gh.stop.as_deref() == Some(crate::duet_mailbox::STATE_UNREADABLE) =>' \
  '            if gh.stop.as_deref() == Some("") =>' \
  --expect-fail 'bot::connect::tests::a_state_file_that_does_not_read_is_said_on_the_page' \
  -- cargo test -p aibd --locked --lib 'bot::connect::tests::a_state_file_that_does_not_read_is_said_on_the_page'
# BNR15 (a letter queued before a stop is queued again)
python3 -I scripts/knife.py crates/aibd/src/bot/codex_pass.rs \
  '            if queued(&state.lock().unwrap_or_else(|e| e.into_inner())) {' \
  '            if now < 0 && queued(&state.lock().unwrap_or_else(|e| e.into_inner())) {' \
  --expect-fail 'bot::codex_pass::tests::a_letter_is_on_disk_before_it_is_marked_and_an_old_answer_is_not_given_twice' \
  -- cargo test -p aibd --locked --lib 'bot::codex_pass::tests::a_letter_is_on_disk_before_it_is_marked_and_an_old_answer_is_not_given_twice'
# BNR16 (seats that could not be read take the held answers with them)
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  '        if rows.gone(&l.seat) {' \
  '        if !rows.seats().contains(&l.seat) {' \
  --expect-fail 'bot::held::tests::seats_that_could_not_be_read_lose_no_answer' \
  -- cargo test -p aibd --locked --lib 'bot::held::tests::seats_that_could_not_be_read_lose_no_answer'
# BNR17 (a newer answer goes in ahead of the held ones)
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  '    if !behind {' \
  '    if !behind || now >= 0 {' \
  --expect-fail 'bot::held::tests::a_full_conversation_keeps_its_order_and_holds_no_other_back' \
  -- cargo test -p aibd --locked --lib 'bot::held::tests::a_full_conversation_keeps_its_order_and_holds_no_other_back'
# BNR18 (a conversation that never takes an answer blocks the ones behind it for a week)
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  '    if said == Said::Later {' \
  '    if said != Said::In {' \
  --expect-fail 'bot::held::tests::a_conversation_that_never_takes_it_closes_the_letter_and_blocks_nothing' \
  -- cargo test -p aibd --locked --lib 'bot::held::tests::a_conversation_that_never_takes_it_closes_the_letter_and_blocks_nothing'
# BNR19 (an answer past its week is dropped untried)
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  '        } else if let Some(p) = put(rows, id, l, now) {' \
  '        } else if let Some(p) = put(rows, id, l, now).filter(|_| now - l.at < KEEP_SECS) {' \
  --expect-fail 'bot::held::tests::a_week_old_line_and_one_of_a_closed_seat_go' \
  -- cargo test -p aibd --locked --lib 'bot::held::tests::a_week_old_line_and_one_of_a_closed_seat_go'
# BNR20 (an API is paid for an answer that has no place to go)
python3 -I scripts/knife.py crates/aibd/src/bot/api_pass.rs \
  '            if w.post_id.is_none() {' \
  '            if w.post_id.is_none() && now < 0 {' \
  --expect-fail 'bot::api_pass::tests::a_letter_no_post_can_answer_is_not_paid_for' \
  -- cargo test -p aibd --locked --lib 'bot::api_pass::tests::a_letter_no_post_can_answer_is_not_paid_for'
# BNR21 (the same key with other words is taken as not in)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  '            200..=299 | 409 => Said::In,' \
  '            200..=299 => Said::In,' \
  --expect-fail 'duet_mailbox::tests::what_a_conversation_answers_is_in_later_or_never' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::what_a_conversation_answers_is_in_later_or_never'
# BNR0 control: a word after a comment changes nothing; every test above stays green
cargo run -q --locked -p aib-xtask -- knife-control --name BNR0 \
  --mark crates/aibd/src/bot/held.rs "/// Try the held lines again, oldest first; how many got into their conversation. One conversation" \
  --named 'bot::connect::tests::a_resume_body_takes_the_seat_and_nothing_else' \
  --named 'bot::held::tests::a_line_the_conversation_does_not_take_is_kept_over_a_restart_and_posted_once' \
  --named 'bot::api_pass::tests::an_answer_the_conversation_does_not_take_is_not_asked_for_again' \
  --named 'bot::api_pass::tests::the_daily_count_is_on_disk_before_the_answer' \
  --named 'duet_mailbox::tests::a_letter_whose_answer_was_lost_on_the_line_is_not_posted_again' \
  --named 'duet_mailbox::tests::an_aibd_stopped_after_a_post_does_not_post_the_letter_again' \
  --named 'duet_mailbox::tests::a_posted_letter_is_on_disk_before_its_row_is_marked' \
  --named 'duet_mailbox::tests::a_reply_the_conversation_does_not_take_is_kept_and_posted_later' \
  --named 'duet_mailbox::tests::a_reply_the_ledger_could_not_take_is_read_again' \
  --named 'bot::transport_codex::tests::the_same_words_again_wait_for_a_turn_of_their_own' \
  --named 'bot::codex_pass::tests::a_letter_is_on_disk_before_it_is_marked_and_an_old_answer_is_not_given_twice' \
  --named 'bot::connect::tests::a_state_file_that_does_not_read_is_said_on_the_page' \
  --named 'bot::held::tests::seats_that_could_not_be_read_lose_no_answer' \
  --named 'bot::held::tests::a_full_conversation_keeps_its_order_and_holds_no_other_back' \
  --named 'bot::held::tests::a_conversation_that_never_takes_it_closes_the_letter_and_blocks_nothing' \
  --named 'bot::held::tests::a_week_old_line_and_one_of_a_closed_seat_go' \
  --named 'bot::api_pass::tests::a_letter_no_post_can_answer_is_not_paid_for' \
  --named 'duet_mailbox::tests::what_a_conversation_answers_is_in_later_or_never' \
  -- cargo test -p aibd --locked --lib -- duet_mailbox:: bot::
