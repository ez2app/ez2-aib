#!/usr/bin/env bash
# aib-knives: os=unix
# An API bot's slow answer does not hold the mailbox up (crates/aibd/src/bot/beside.rs): one run at
# a time on a thread of its own, a line posted meanwhile looked at after it, and each held line
# tried only by the thread that sends its seat's letters (bot/held.rs). Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# BSD1 (a line posted while one runs is forgotten)
python3 -I scripts/knife.py crates/aibd/src/bot/beside.rs \
  '                n.again |= woken;' \
  '                n.again |= woken && false;' \
  --expect-fail 'bot::beside::tests::a_run_that_panics_ends_all_the_same' \
  -- cargo test -p aibd --locked --lib 'bot::beside::tests::a_run_that_panics_ends_all_the_same'
# BSD2 (two at once)
python3 -I scripts/knife.py crates/aibd/src/bot/beside.rs \
  '            if n.busy {' \
  '            if n.busy && woken {' \
  --expect-fail 'bot::beside::tests::a_slow_answer_holds_nobody_up_and_a_line_posted_meanwhile_is_looked_at_after' \
  -- cargo test -p aibd --locked --lib 'bot::beside::tests::a_slow_answer_holds_nobody_up_and_a_line_posted_meanwhile_is_looked_at_after'
# BSD3 (looked at again though nothing was posted)
python3 -I scripts/knife.py crates/aibd/src/bot/beside.rs \
  $'                busy: true,\n                again: false,' \
  $'                busy: true,\n                again: woken,' \
  --expect-fail 'bot::beside::tests::a_slow_answer_holds_nobody_up_and_a_line_posted_meanwhile_is_looked_at_after' \
  -- cargo test -p aibd --locked --lib 'bot::beside::tests::a_slow_answer_holds_nobody_up_and_a_line_posted_meanwhile_is_looked_at_after'
# BSD4 (any thread tries any seat's held line)
python3 -I scripts/knife.py crates/aibd/src/bot/held.rs \
  '    held.retain(|_, l| mine(&l.seat));' \
  '    held.retain(|_, l| mine(&l.seat) || true);' \
  --expect-fail 'bot::held::tests::only_the_seats_asked_for_are_tried' \
  -- cargo test -p aibd --locked --lib 'bot::held::tests::only_the_seats_asked_for_are_tried'
# BSD5 (an API seat's held answer waits for ever once its bot is set up no longer)
python3 -I scripts/knife.py crates/aibd/src/bot/beside.rs \
  '    if !set && !rows.held().values().any(|l| is_api(rows, &l.seat)) {' \
  '    if !set {' \
  --expect-fail 'bot::beside::tests::a_tick_tries_each_held_line_where_its_seats_letters_go' \
  -- cargo test -p aibd --locked --lib 'bot::beside::tests::a_tick_tries_each_held_line_where_its_seats_letters_go'
# BSD6 (the carriers' thread tries an API seat's held answer too)
python3 -I scripts/knife.py crates/aibd/src/bot/beside.rs \
  '    let n = super::held::retry(rows.as_ref(), now(), &|s| !is_api(rows, s));' \
  '    let n = super::held::retry(rows.as_ref(), now(), &|_| true);' \
  --expect-fail 'bot::beside::tests::a_tick_tries_each_held_line_where_its_seats_letters_go' \
  -- cargo test -p aibd --locked --lib 'bot::beside::tests::a_tick_tries_each_held_line_where_its_seats_letters_go'
# BSD0 control: a word after a comment changes nothing; the tests above stay green
cargo run -q --locked -p aib-xtask -- knife-control --name BSD0 \
  --mark crates/aibd/src/bot/beside.rs "/// The one run, and whether another is wanted when it ends." \
  --named 'bot::beside::tests::a_slow_answer_holds_nobody_up_and_a_line_posted_meanwhile_is_looked_at_after' \
  --named 'bot::beside::tests::a_run_that_panics_ends_all_the_same' \
  --named 'bot::beside::tests::a_tick_tries_each_held_line_where_its_seats_letters_go' \
  --named 'bot::held::tests::only_the_seats_asked_for_are_tried' \
  -- cargo test -p aibd --locked --lib -- bot::beside:: bot::held::
