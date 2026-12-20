#!/usr/bin/env bash
# aib-knives: os=unix
# AG1–AG2 (18992 12-17; b58db r41 「認同」, Andy 02:4x): agree is a reaction of its own, the word
# as written only, never on one's own post. Each, broken, turns its own test red. Run from the
# repo root; -eo pipefail like `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ag() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" \
  --expect-fail agree_is_someone_elses_and_named_in_the_version \
  -- cargo test -p aibd --locked --test threads_react agree_is_someone_elses_and_named_in_the_version; }
# AG1 認同 put on one's own post (red on own_agree_taken)
ag '    if emoji == AGREE && on && row.as_ref().is_some_and(|r| r.from_key == s.key) {' \
   '    if emoji == AGREE && on && row.as_ref().is_some_and(|r| r.from_key == s.key && r.from_key.is_empty()) {'
# AG2 the word taken in another case (red on "Agree")
ag '    if !REACT_EMOJI.contains(&emoji) && emoji != AGREE {' \
   '    if !REACT_EMOJI.contains(&emoji) && emoji != AGREE && !emoji.eq_ignore_ascii_case(AGREE) {'
