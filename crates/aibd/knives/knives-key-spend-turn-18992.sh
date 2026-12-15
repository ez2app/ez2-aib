#!/usr/bin/env bash
# aib-knives: os=any
# KS1–KS5 (18992 12-15, 9ad07): a key is charged a turn's own cost (claude's
# model_usage_since_last_result, every model the turn used), never the conversation's running
# total: a program's first total (a resumed conversation's whole cost) adds nothing.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
U=crates/aibd/src/usage.rs
# the test name written out: the knife contract reads only $1..$9
ks() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::a_key_is_charged_this_turns_cost_only \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_key_is_charged_this_turns_cost_only; }
# KS1 a program's first total charged whole (reason: whole_total_charged)
ks crates/aibd/src/account_relay.rs $'        Some(l) if total >= l => total - l,\n        _ => 0.0,' $'        Some(l) if total >= l => total - l,\n        _ => total,'
# KS2 the turn's own cost not used (reason: turns_own_cost_not_used)
ks crates/aibd/src/account_relay.rs '    if let Some(c) = this_turn {' '    if let Some(c) = this_turn.filter(|_| false) {'
# KS3 a negative cost added (reason: negative_cost_added)
ks crates/aibd/src/account_relay.rs '            .filter(|c| c.is_finite() && *c >= 0.0)' '            .filter(|c| c.is_finite())'
# KS4 only one model's cost (a subagent's left out; reason: a_models_cost_left_out)
ks crates/aibd/src/account_relay.rs $'            .values()\n            .filter_map(|m| m.get("costUSD").and_then(Value::as_f64))' $'            .values()\n            .take(1)\n            .filter_map(|m| m.get("costUSD").and_then(Value::as_f64))'
# KS5 the result line's own cost not passed on (reason: turns_own_cost_not_read)
ks crates/aibd/src/usage.rs '                    crate::account_relay::record_key_spend(sid, total, this_turn);' '                    crate::account_relay::record_key_spend(sid, total, this_turn.filter(|_| false));'
