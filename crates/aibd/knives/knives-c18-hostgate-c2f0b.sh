#!/usr/bin/env bash
# aib-knives: os=unix
# HG1–HG13 (C18, c2f0b LIST-host-seat-outbound-tools r1; 3e53b PREREAD r1 + 20:29 裁定 甲): a host
# seat's token reaches its six acts and nothing else, at two fences each with its own test: the
# guard (a host-only token goes to /act alone) and the act gate (a closed list; the seat is host
# by its token or by its record). Not knifed, said as it is: a store that cannot be read is
# refused (seat_record_unread in host_seat_gate) and no test can make the store fail there.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
gi() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test host_seat_tools_only "$4"; }
ga() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test host_seat_answer_kept "$4"; }
gt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test host_seat_tree_closed "$4"; }
hx() { python3 -I scripts/knife.py crates/aibd/src/host_exec.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "host_exec::tests::$3"; }
tk() { python3 -I scripts/knife.py crates/aibd/src/seat_token.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_token::tests::$3"; }
sr() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seats::tests::$3"; }
sk() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_token::tests::$3"; }
# HG1 the guard lets a host seat's token list seats, write the tree or read another's folder
gi crates/aibd/src/guard.rs \
   '        if crate::seat_token::tokens().host_only(&key) {' \
   '        if crate::seat_token::tokens().host_only(&key) && false {' \
   a_host_seats_token_reaches_its_six_acts_and_nothing_else
# HG2 the act gate is not asked: a host seat sends, posts, writes its line
gi crates/aibd/src/seat_input.rs \
   '            if let Some(r) = crate::host_exec::host_seat_gate(&st, &key, &body).await {' \
   '            if let Some(r) = crate::host_exec::host_seat_gate(&st, &key, &body).await.filter(|_| false) {' \
   a_host_seats_token_reaches_its_six_acts_and_nothing_else
# HG3 the closed list lets any act by
hx '        .is_some_and(|t| HOST_SEAT_ACTS.contains(&t))' \
   '        .is_some_and(|t| !t.is_empty())' \
   a_host_seat_makes_its_six_acts_and_no_other
# HG4 a seat whose record says host is let by when its token was not issued host-only
gi crates/aibd/src/host_exec.rs \
   '            tokens.host_only(key) || meta.is_some_and(|m| m.mode.as_deref() == Some("host"))' \
   '            tokens.host_only(key) || meta.is_some_and(|m| m.mode.as_deref() == Some("nope"))' \
   a_host_seats_token_reaches_its_six_acts_and_nothing_else
# HG5 a mode aibd does not know gets an ordinary token
tk '    !matches!(mode, "dgrs" | "safe" | "work")' \
   '    mode == "host"' \
   a_host_seats_token_is_host_only_and_no_other
# HG6 a new token for the seat leaves the old key marked (or a stale mark is read)
tk '            g.host_only.remove(&old);' \
   '            let _ = &old; // knife' \
   a_host_seats_token_is_host_only_and_no_other
# HG7 aibd's own start issues a token without the seat's mode
sk '    let token = crate::seat_token::tokens().issue_mode(seat_id, mode).map_err(' \
   '    let token = crate::seat_token::tokens().issue(seat_id).map_err(' \
   aibds_own_start_issues_by_mode
# HG8 a host seat posts in a conversation (its brought-back turn answer lands there)
ga crates/aibd/src/threads.rs \
   '    if s.host && !s.is_person() {' \
   '    if s.host && !s.is_person() && false {' \
   a_host_seats_answer_stays_in_its_own_window
# HG9 the conversation is told nothing where the host seat's answer would have been
ga crates/aibd/src/reply_back.rs \
   '        if code.as_deref() == Some(crate::host_exec::HOST_TOOLS_ONLY) {' \
   '        if code.as_deref() == Some("nope") {' \
   a_host_seats_answer_stays_in_its_own_window
# HG10 a host seat is given the talk tools (send, post, status line, handoff, proposal)
sr '    let mut allowed: Vec<&str> = if mode == "host" || mode == crate::site_seat::MODE {' \
   '    let mut allowed: Vec<&str> = if mode == "nope" || mode == crate::site_seat::MODE { // knife' \
   a_seat_gets_aibds_one_server_and_its_two_tools_only
# HG11 a host seat gets the status-line gate (it would be stopped every turn for no seat_now)
sr '    if gate && !aib_seatopen::in_folder(mode) && mode != "host" {' \
   '    if gate && !aib_seatopen::in_folder(mode) { // knife' \
   a_seat_gets_aibds_one_server_and_its_two_tools_only
# HG12 a token issued host-only is let by at the act gate when the seat's record says otherwise
gi crates/aibd/src/host_exec.rs \
   '            tokens.host_only(key) || meta.is_some_and(|m| m.mode.as_deref() == Some("host"))' \
   '            tokens.host_only(&[0u8; 32]) || meta.is_some_and(|m| m.mode.as_deref() == Some("host"))' \
   a_host_seats_token_reaches_its_six_acts_and_nothing_else
# HG13 a reviewer reads a host seat's folder
gt crates/aibd/src/tree_read.rs \
   '            if host_author {' \
   '            if host_author && false {' \
   no_seat_reads_a_host_seats_tree
echo "knives-c18-hostgate: 13/13 bite"
