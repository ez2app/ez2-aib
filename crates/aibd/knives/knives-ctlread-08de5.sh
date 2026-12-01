#!/usr/bin/env bash
# aib-knives: os=unix
# CR1–CR5 (08de5 11-30; DECISION-council-ez2scope-ebab8-1130 0d, 3e53b REVIEW-ctlread 甲):
# the start-up token asks the two listed read-only acts and nothing else, refused in aibd; an
# act named for a login, link, key or token never goes on the list; each answered call leaves
# one event of its type, status and caller kind only; a card's gate is asked at most once a
# second. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
cl() { python3 -I scripts/knife.py crates/aibd/src/ctl_read.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "ctl_read::tests::$3"; }
pg() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_test_code_becomes_a_card_only_with_the_owners_fingerprint \
  -- cargo test -p aibd --locked --test ez2_host_page a_test_code_becomes_a_card_only_with_the_owners_fingerprint; }
# CR1 any type is taken as a listed one
cl '    CTL_READ_ACTS.iter().find(|a| **a == k).copied()' \
   '    CTL_READ_ACTS.iter().find(|a| **a == k || !k.is_empty()).copied() // knife' \
   the_start_up_token_reads_two_acts_named_word_for_word
# CR2 a login act may be listed
cl 'const NEVER: [&str; 4] = ["login", "link", "key", "token"];' \
   'const NEVER: [&str; 4] = ["logon", "link", "key", "token"]; // knife' \
   the_start_up_token_reads_two_acts_named_word_for_word
# CR3 the start-up token's reads are not answered (it falls to the paired-page refusal)
pg crates/aibd/src/seat_input.rs \
   '        Caller::StartupToken => return crate::ctl_read::act(st, body).await,' \
   '        Caller::StartupToken if false => return crate::ctl_read::act(st, body).await, // knife'
# CR4 a card's gate is asked twice in a second
pg crates/aibd/src/ez2_host.rs \
   '        if !take_turn(&row.id, std::time::Instant::now()) {' \
   '        if !take_turn(&row.id, std::time::Instant::now()) && row.id.is_empty() { // knife'
# CR5 the event keeps what was asked
pg crates/aibd/src/ctl_read.rs \
   '        payload: json!({"type": kind, "status": status, "caller": "startup_token"}),' \
   '        payload: json!({"type": kind, "status": status, "caller": "startup_token", "body": ""}), // knife'
echo "KNIVES-OK ctlread 5"
