#!/usr/bin/env bash
# The shortcut skips codes only when a live page was confirmed in this server run.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
python3 -I scripts/knife.py crates/aibd/src/pairing.rs \
  '                && pair.state(now) == PairState::Confirmed' \
  '                && (pair.state(now) == PairState::Confirmed || pair.state(now) == PairState::AwaitingConfirmation)' \
  --expect-fail pairing::tests::shortcut_reuses_only_a_live_page_confirmed_here -- cargo test -p aibd --locked --lib pairing::tests::shortcut_reuses_only_a_live_page_confirmed_here
echo "KNIVES-OK nowin-pair 1"
