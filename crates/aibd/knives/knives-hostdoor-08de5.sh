#!/usr/bin/env bash
# aib-knives: os=unix
# A host seat takes the owner's words only: what it reads, not only what is written to it
# (3e53b REVIEW-jia7-seatmove-hostpaths 11-29: the catch-up block, thread_view / thread_list,
# the inbox; L1 a mode not read). Each rule, broken, turns its own test red. Run from the repo root.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
hl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aibd --locked --lib "$4"; }
hi() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aibd --locked --test host_seat_person_only "$4"; }
# HD1 a host seat is told what was said in its conversations
hl crates/aibd/src/catch_up.rs \
   '    mode == Some("host")' \
   '    false && mode == Some("host") // knife' \
   a_host_seat_is_told_nothing_of_its_conversations
# HD2 the catch-up does not ask (the posts are told to a host seat as to a dgrs one)
hl crates/aibd/src/catch_up.rs \
   '                .filter(|_| !nothing)' \
   '                .filter(|_| !nothing || true) // knife' \
   a_host_seat_is_told_nothing_of_its_conversations
# HD3 a host seat reads a post that does not say who its sender was
hl crates/aibd/src/threads.rs \
   '        && flag("sender_safe") == Some(false)' \
   '        && flag("sender_safe") != Some(true) // knife' \
   a_host_seat_reads_the_owners_posts_alone
# HD4 a host seat reads a seat's post that calls itself a person's
hl crates/aibd/src/threads.rs \
   '    p.from_key.starts_with("human:")' \
   '    (true || p.from_key.starts_with("human:")) // knife' \
   a_host_seat_reads_the_owners_posts_alone
# HD5 the view gives a host seat every post's text
hi crates/aibd/src/threads.rs \
   '                    let body = body && (!s.host || p.from_key == s.key || host_reads(p));' \
   '                    let body = body && (true || !s.host || p.from_key == s.key || host_reads(p)); // knife' \
   another_seats_words_do_not_reach_a_host_seat_and_the_owners_do
# HD6 a title a user folder page wrote (or a seat) is shown to a host seat
hl crates/aibd/src/threads.rs \
   '    if built_in.is_some_and(|k| k == t.opened_by) {' \
   '    if built_in.is_some_and(|k| k == t.opened_by || t.opened_by.starts_with("human:")) { // knife' \
   a_host_seat_reads_the_owners_posts_alone
# HD7 a host seat's inbox shows another seat's open letter
hi crates/aibd/src/messages.rs \
   '                .filter(|r| !host || host_inbox_shows(r))' \
   '                .filter(|r| !host || true || host_inbox_shows(r)) // knife' \
   another_seats_words_do_not_reach_a_host_seat_and_the_owners_do
# HD8 a user folder page's row is shown in a host seat's inbox (re-anchored 18992 12-15: the rule is host_inbox_shows_of, which the open-letter counts share)
hl crates/aibd/src/messages.rs \
   '        && item.get("user_page").and_then(Value::as_bool) != Some(true)' \
   '        && (true || item.get("user_page").and_then(Value::as_bool) != Some(true)) // knife' \
   a_host_seats_inbox_shows_the_owners_rows_alone
# HD9 a move goes on when the seat's mode could not be read
hl crates/aibd/src/seat_move.rs \
   '    if f.mode_unread {' \
   '    if false && f.mode_unread { // knife' \
   a_host_seat_is_no_target_of_a_move
# HD10 a host seat reads a refused call by the id the view gave it (3e53b REVIEW-jia8 L2)
hi crates/aibd/src/messages.rs \
   '            .filter(|r| !host || host_reads_row(r))' \
   '            .filter(|r| !host || true || host_reads_row(r)) // knife' \
   another_seats_words_do_not_reach_a_host_seat_and_the_owners_do
# HD11 a refused call under the owner's key is read by its id
hl crates/aibd/src/messages.rs \
   '    host_inbox_shows(r) && r.item.get("failed").and_then(Value::as_bool) != Some(true)' \
   '    host_inbox_shows(r) // knife' \
   a_host_seats_inbox_shows_the_owners_rows_alone
# HD12 a host seat given a reviewer's role runs a check (3e53b REVIEW-jia9)
hl crates/aibd/src/verify_run.rs \
   '    mode != Some("host")' \
   '    mode != Some("host") || true // knife' \
   a_host_seat_runs_no_check
# HD13 the call site stops asking the mode. C18 (3e53b 20:29): a host seat's token is refused
# before this act now, so no walk reaches this line; the call site is a second fence with no
# behaviour test, pinned by its source text in the unit test (08de5 20:26 point 3)
hl crates/aibd/src/verify_run.rs \
   '    if !mode_may_verify(mode.as_deref()) {' \
   '    if false && !mode_may_verify(mode.as_deref()) { // knife' \
   a_host_seat_runs_no_check
# HD14 a host seat is fetched into: the rule itself (C18: the walk no longer reaches it)
hl crates/aibd/src/seat_fetch.rs \
   '    mode != Some("host")' \
   '    mode != Some("host") || true // knife' \
   a_host_seat_is_not_fetched_into
# HD14b the call site stops asking the mode: a second fence with no behaviour test, pinned by
# its source text in the unit test (C18; 08de5 20:26 point 3)
hl crates/aibd/src/seat_fetch.rs \
   '    if !mode_may_fetch(meta.mode.as_deref()) {' \
   '    if false && !mode_may_fetch(meta.mode.as_deref()) { // knife' \
   a_host_seat_is_not_fetched_into
# HD15 a timed sentence already set on a host seat is sent (Andy 11-29 13:0x)
hl crates/aibd/src/seat_tick.rs \
   '    if !mode_takes_tick(mode) {' \
   '    if false && !mode_takes_tick(mode) { // knife' \
   a_host_seat_takes_no_timed_sentence
# HD16 a timed sentence is set on a real host seat (the owner is asked)
hi crates/aibd/src/seat_tick.rs \
   '            if !mode_takes_tick(mode.as_deref()) {' \
   '            if false && !mode_takes_tick(mode.as_deref()) { // knife' \
   another_seats_words_do_not_reach_a_host_seat_and_the_owners_do
