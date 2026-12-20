#!/usr/bin/env bash
# aib-knives: os=unix
# Dots through the Codex desktop app (shared bot core plan §9, batch 8; crates/aibd/src/bot/ws.rs,
# transport_codex.rs): only this computer's App Server is reached, only a WebSocket server that
# answers the handshake right is talked to, only a desktop conversation id is kept, and an approval
# or tool request from the App Server is refused, never answered yes. Each rule broken turns its
# test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# DOT1 (an address on another computer is taken)
python3 -I scripts/knife.py crates/aibd/src/bot/ws.rs \
  '        if !matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]") {' \
  '        if host.is_empty() && !matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]") {' \
  --expect-fail 'bot::ws::tests::only_this_computers_addresses_are_taken' \
  -- cargo test -p aibd --locked --lib 'bot::ws::tests::only_this_computers_addresses_are_taken'
# DOT2 (a server whose accept key is wrong is talked to)
python3 -I scripts/knife.py crates/aibd/src/bot/ws.rs \
  '        if !answer_ok(&head, &key) {' \
  '        if !answer_ok(&head, &key) && head.is_empty() {' \
  --expect-fail 'bot::ws::tests::a_server_with_the_wrong_accept_key_is_refused' \
  -- cargo test -p aibd --locked --lib 'bot::ws::tests::a_server_with_the_wrong_accept_key_is_refused'
# DOT3 (a conversation id that is not a UUID is kept)
python3 -I scripts/knife.py crates/aibd/src/bot/transport_codex.rs \
  '        if !uuid_ok(&self.thread_id) {' \
  '        if !uuid_ok(&self.thread_id) && self.thread_id.is_empty() {' \
  --expect-fail 'bot::transport_codex::tests::settings_take_only_a_local_address_and_a_uuid' \
  -- cargo test -p aibd --locked --lib 'bot::transport_codex::tests::settings_take_only_a_local_address_and_a_uuid'
# DOT4 (an approval request from the App Server goes unanswered instead of refused)
python3 -I scripts/knife.py crates/aibd/src/bot/transport_codex.rs \
  '                if let Some(their) = msg.get("id") {' \
  '                if let Some(their) = msg.get("id").filter(|_| false) {' \
  --expect-fail 'bot::transport_codex::tests::a_letter_is_queued_and_its_turn_answers_it' \
  -- cargo test -p aibd --locked --lib 'bot::transport_codex::tests::a_letter_is_queued_and_its_turn_answers_it'
# DOT0 control: a word after a comment changes nothing; every test above stays green
cargo run -q --locked -p aib-xtask -- knife-control --name DOT0 \
  --mark crates/aibd/src/bot/transport_codex.rs '                // thread/queue/* are experimental in the App Server (1.x: 0.156.1)' \
  --named 'bot::ws::tests::only_this_computers_addresses_are_taken' \
  --named 'bot::ws::tests::a_server_with_the_wrong_accept_key_is_refused' \
  --named 'bot::transport_codex::tests::settings_take_only_a_local_address_and_a_uuid' \
  --named 'bot::transport_codex::tests::a_letter_is_queued_and_its_turn_answers_it' \
  -- cargo test -p aibd --locked --lib bot::
