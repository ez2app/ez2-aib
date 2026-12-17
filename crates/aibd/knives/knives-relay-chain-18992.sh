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
# RF4 (9ad07 q_f75c7f9b) moving seats are not shared out: all go to the first free account
rc '            .min_by_key(|(i, id)| (on.get(*id).copied().unwrap_or(0), *i))' \
   '            .min_by_key(|(i, id)| (on.get(*id).copied().unwrap_or(0) * 0, *i))' \
   full_seats_are_shared_out_over_the_free_accounts
# RF8 (9ad07 q_f75c7f9b) a fixed number of seats moves a look
rc '        let go: Vec<String> = due.into_iter().map(|(_, s)| s).collect();' \
   '        let go: Vec<String> = due.into_iter().map(|(_, s)| s).take(1).collect();' \
   moves_count_down_then_all_go_and_a_stop_holds
# RF5 (②) the person's stop is tried again on the next look
rc '            if !held.contains_key(s) && !self.pending.contains_key(s) {' \
   '            if (!held.contains_key(s) || !s.is_empty()) && !self.pending.contains_key(s) {' \
   moves_count_down_then_all_go_and_a_stop_holds
# RF6 (②) a move goes before its countdown is over
rc '            .filter(|(_, at)| now.saturating_sub(**at) >= MOVE_COUNTDOWN_S || **at == 0)' \
   '            .filter(|(_, at)| now.saturating_sub(**at) >= MOVE_COUNTDOWN_S.min(0) || **at == 0)' \
   moves_count_down_then_all_go_and_a_stop_holds
# RF7 (③) a seat on a working account moves back when its old account frees
rc '        if !b.full(&cur, t) {' '        if !b.full(&cur, t) && cur.len() > 99 {' \
   a_seat_that_moved_does_not_move_back_when_the_old_account_frees
# RF9 (9ad07) a given account that filled meanwhile is still taken (and said)
rc '            .filter(|id| *id != from && !b.full(id, t) && usable(home, id));' \
   '            .filter(|id| *id != from && (!b.full(id, t) || !id.is_empty()) && usable(home, id));' \
   the_relay_says_the_account_really_used
