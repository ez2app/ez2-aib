#!/usr/bin/env bash
# aib-knives: os=unix
# CT2 CT3 N2 (6770f IFACE-confirm-typed-6770f-1128; 3e53b PRE-READ-confirm-typed-3e53b-1128 L1
# N2): the red-level ask types the phrase before the fingerprint on the same ticket; anything but
# typed refuses the ticket with no fingerprint window; one typing window at a time. The phrase
# comparison itself is crates/aib-sys/knives/knives-typed-6770f.sh. Broken, each turns its test
# red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
to() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "owner_ok::tests::$3" \
  -- cargo test -p aibd --locked --lib "owner_ok::tests::$3"; }
# CT2 a cancel / mistype / time-out / no window goes on to the fingerprint (taken as typed)
to '            if let Some(no) = typed_refusal(said) {' '            if let Some(no) = typed_refusal(said).filter(|_| false) { // knife' only_the_phrase_typed_goes_on_to_the_fingerprint
# CT3 the typing window is skipped (straight to the fingerprint)
to '            if let Some(ty) = typed {' '            if let Some(ty) = typed.filter(|_| false) { // knife' only_the_phrase_typed_goes_on_to_the_fingerprint
# N2 a second typing window while one is open
to '            Some(_) if self.typing.swap(true, std::sync::atomic::Ordering::SeqCst) => {' '            Some(_) if self.typing.swap(true, std::sync::atomic::Ordering::SeqCst) && false => { // knife' one_typing_window_at_a_time
# L1 (3e53b REVIEW-typed) a window that could not get its time limit is taken as typed
to '        A::Unavailable("no_timer") => Some("typed_no_timer"),' '        A::Unavailable("no_timer") => None, // knife' only_the_phrase_typed_goes_on_to_the_fingerprint
# L1 the typing slot is never given back (every later red ask typed_busy)
to '            .store(false, std::sync::atomic::Ordering::SeqCst);' '            .store(true, std::sync::atomic::Ordering::SeqCst); // knife' only_the_phrase_typed_goes_on_to_the_fingerprint
# 3e53b L1 the fingerprint gets the whole ticket again after a slow typing (outlives it)
to '                left = (now + TICKET_SECS).saturating_sub((me.clock)());' '                left = TICKET_SECS.max((now + TICKET_SECS).saturating_sub((me.clock)())); // knife' the_fingerprint_gets_what_typing_left_of_the_ticket
# 3e53b L1 a fingerprint window is raised when typing used the ticket up
to '                if left == 0 {' '                if left == 0 && false { // knife' the_fingerprint_gets_what_typing_left_of_the_ticket
# CR2 (3e53b PRE-READ-red-delete) a red delete is asked with the fingerprint alone
to '        if typed.is_none() && TYPED_ONLY.contains(&ask.operation) {' '        if typed.is_none() && TYPED_ONLY.contains(&ask.operation) && false { // knife' a_red_delete_opens_no_fingerprint_only_ticket
