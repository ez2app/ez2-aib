#!/usr/bin/env bash
# aib-knives: os=unix
# XR1–XR8 (msg_release.rs; 18992 12-18; r46 DESIGN-msg-need-wake r2 §1 A1, afb95 REVIEW §5-1 M1 and
# appendix): a held letter goes back in the queue with its hold marks off; sent on to another seat
# it is judged as its original sender (by the row's own key) and keeps that sender; the old row is
# superseded by the new. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xr() { python3 -I scripts/knife.py crates/aibd/src/msg_release.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "msg_release::tests::$3"; }
xi() { python3 -I scripts/knife.py crates/aibd/src/msg_release.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test msg_release "$3"; }
# XR1 (M1, MN10) the sender's mode is not judged: a safe seat's letter goes on to a dgrs seat
xr '    crate::seat_send::may_send(from.mode.as_deref(), to_mode, dgrs_on)' \
   '    crate::seat_send::may_send(from.mode.as_deref().and(to_mode), to_mode, dgrs_on)' \
   a_safe_seats_letter_is_not_sent_on_to_a_dgrs_seat
# XR2 (appendix) a sender aibd does not know is judged as another seat
xr '    let Some(from) = metas.iter().find(|m| m.seat_id == from) else {' \
   '    let Some(from) = metas.iter().find(|m| m.seat_id == from).or(metas.first()) else {' \
   a_safe_seats_letter_is_not_sent_on_to_a_dgrs_seat
# XR3 the hold's marks stay on a released letter
xr '        it.remove(k);' '        let _ = it.get(k);' \
   a_held_letter_goes_back_in_the_queue_without_its_hold_marks
# XR4 (§5-1) a letter sent on takes another sender
xr '        from_key: old.from_key.clone(),' '        from_key: to_key.clone(),' \
   a_letter_sent_on_keeps_its_sender_and_the_old_one_is_superseded
# XR5 the old row does not name what superseded it
xr '    it.insert("superseded_by".into(), json!(new_id));' '    it.insert("superseded_by".into(), json!(new_id.len()));' \
   a_letter_sent_on_keeps_its_sender_and_the_old_one_is_superseded
# XR6 (M1, MN10) the release judges the letter's own seat, not where it is sent
xi '    if let Err(code) = may_reach(&row, &to, &metas, crate::seat_input::dgrs_input_on()) {' \
   '    if let Err(code) = may_reach(&row, &here, &metas, crate::seat_input::dgrs_input_on()) {' \
   a_held_letter_is_sent_again_by_the_page_only_and_never_past_its_senders_rules
# XR7 (L3) a hold code's words come in the wrong language
xr '        "en" => 1,' '        "en" => 0,' every_hold_code_has_the_glossarys_plain_words
# XR8 (L3) a code that puts nothing on hold has words
xr '        .find(|(c, _)| *c == code)' '        .find(|(c, _)| *c == code || !code.is_empty())' \
   every_hold_code_has_the_glossarys_plain_words
