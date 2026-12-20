#!/usr/bin/env bash
# aib-knives: os=unix
# b58db r42 (Token 曲線): GET /api/v1/seats/{id}/usage?by=hour sums a seat's turns by hour over
# the last 168 hours, for the built-in page only. Each rule, broken, turns its own test red.
# Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
uh() { python3 -I scripts/knife.py crates/aibd/src/turn_usage.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "turn_usage::tests::$3"; }
# UH1 hours before the window are kept
uh '        .filter(|h| *h >= lo_h && *h > 0)' '        .filter(|h| (*h >= lo_h || true) && *h > 0)' \
   a_seats_turns_are_summed_by_hour_over_the_last_168_hours
# UH2 an hour with no key turn says its cost as 0
uh '            "turns": 0, "cost_usd": null, "methods": {}})' '            "turns": 0, "cost_usd": 0.0, "methods": {}})' \
   a_seats_turns_are_summed_by_hour_over_the_last_168_hours
# UH3 an unknown sign-in way is counted as itself
uh '        .filter(|m| METHODS.contains(m))' '        .filter(|m| METHODS.contains(m) || true)' \
   a_seats_turns_are_summed_by_hour_over_the_last_168_hours
# UH4 tokens are not summed (the last turn's only)
uh '        e[k] = json!(e[k].as_u64().unwrap_or(0).saturating_add(add));' \
   '        e[k] = json!(e[k].as_u64().unwrap_or(0).max(add));' \
   a_seats_turns_are_summed_by_hour_over_the_last_168_hours
# UH5 a turn counted twice
uh '    e["turns"] = json!(e["turns"].as_u64().unwrap_or(0) + 1);' \
   '    e["turns"] = json!(e["turns"].as_u64().unwrap_or(0) + 2);' \
   a_seats_turns_are_summed_by_hour_over_the_last_168_hours
# UH6 any caller reads it
uh '    if !page_ok {' '    if !page_ok && false {' the_hourly_usage_is_the_built_in_pages_only
