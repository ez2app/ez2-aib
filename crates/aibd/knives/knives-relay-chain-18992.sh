#!/usr/bin/env bash
# aib-knives: os=unix
# DESIGN-auto-relay r5 F3 + F1 (18992; afb95 app. 4 L2): a relay whose first turn bounces off the next
# account's limit does not count toward the 10-minute guard, and in one chain each account is
# tried at most once. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rc() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "account_relay::tests::$3"; }
# RC1 a bounce still waits the 10 minutes
rc '    may || c.is_some_and(|c| c.bounced)' '    may || c.is_some_and(|c| c.bounced && c.tried.is_empty())' \
   a_bounce_does_not_count_as_a_relay
# RC2 a limit on another account is taken for this relay's bounce
rc '    if c.last_to.as_deref() == Some(id) {' '    if c.last_to.as_deref() == Some(id) || !id.is_empty() {' \
   a_bounce_does_not_count_as_a_relay
# RC3 an account already tried in the chain is tried again
rc '    let tried = |id: &str| chain.is_some_and(|c| c.tried.contains(id));' \
   '    let tried = |id: &str| chain.is_some_and(|c| c.tried.contains(id) && id.is_empty());' \
   three_bounces_then_nothing_left
# RF1 (r5 F1) a seat in a turn is moved by an account change
rc '        if *in_turn || b.waiting.contains_key(seat) {' '        if (*in_turn && seat.is_empty()) || b.waiting.contains_key(seat) {' \
   an_idle_seat_on_a_full_account_moves_on_a_change
# RF2 (r5 F1) a seat on a free account is moved
rc '        if !b.full(&cur, t) {' '        if !b.full(&cur, t) && cur.is_empty() {' \
   an_idle_seat_on_a_full_account_moves_on_a_change
# RF3 (r5 F1) a limit that ended does not change the book's sign
rc '        .filter(|(_, l)| l.until > t)' '        .filter(|(_, l)| l.until > t.min(0))' \
   an_idle_seat_on_a_full_account_moves_on_a_change
