#!/usr/bin/env bash
# aib-knives: os=unix
# What the loop guard leaves out (crates/aibd/src/bot/loop_guard.rs `turns_of`): a post aibd writes
# on the owner's own schedule and the one direct answer to it, and nothing else. Each rule broken
# turns its test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# BWK1 (every answer to a wake is left out, however many)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '.is_some_and(|r| woken.remove(r))' '.is_some_and(|r| woken.contains(r))' \
  --expect-fail "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does" -- cargo test -p aibd --locked --lib "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does"
# BWK2 (a seat's post that says it is a wake is left out)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '        if p.sender_kind.as_deref() == Some("system")' \
  '        if p.sender_kind.as_deref() != Some("human")' \
  --expect-fail "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does" -- cargo test -p aibd --locked --lib "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does"
# BWK3 (any post of aibd's own is left out)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '.is_some_and(|a| ON_SCHEDULE.contains(&a))' '.is_some_and(|a| ON_SCHEDULE.contains(&a) || !a.is_empty())' \
  --expect-fail "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does" -- cargo test -p aibd --locked --lib "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does"
# BWK4 (a timed sentence counts as a bot's turn)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '[&str; 2] = [crate::seat_remind::AUTO_WAKE, "timed_sentence"]' '[&str; 1] = [crate::seat_remind::AUTO_WAKE]' \
  --expect-fail "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does" -- cargo test -p aibd --locked --lib "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does"
# BWK5 (the answer to a wake still counts)
python3 -I scripts/knife.py crates/aibd/src/bot/loop_guard.rs \
  '            woken.insert(p.id.as_str());' '            let _ = woken.len();' \
  --expect-fail "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does" -- cargo test -p aibd --locked --lib "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does"
# BWK0 control: a word after a comment changes nothing; the test stays green
cargo run -q --locked -p aib-xtask -- knife-control --name BWK0 \
  --mark crates/aibd/src/bot/loop_guard.rs "/// Whatever comes after that answer counts as before." \
  --named "bot::loop_guard::tests::a_wake_and_its_one_answer_do_not_count_and_what_follows_does" \
  -- cargo test -p aibd --locked --lib -- bot::loop_guard::
echo "knives-bot-wake: 全咬"
