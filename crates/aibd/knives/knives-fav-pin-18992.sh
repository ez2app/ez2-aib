#!/usr/bin/env bash
# aib-knives: os=unix
# FP1–FP12 (18992 12-09; aeb5c r9-2 MOCK-cmdbar ②④⑥, shape agreed q_d357c92c13912584): a favourite's
# abbreviation (trimmed, at most 8 characters on one line, unique in any case), pinned to the
# command bar (last when pinned, 24 at most, its place dropped when unpinned) and the pinned order
# set whole (exactly the pinned ones); the user folder page's refusal is CK3's, every act of the arm.
# Each, broken, turns its own test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
fp() { python3 -I scripts/knife.py crates/aibd/src/chat_keep.rs "$1" "$2" \
  --expect-fail chat_keep::tests::abbreviations_and_pins_are_kept_in_the_file \
  -- cargo test -p aibd --locked --lib chat_keep::tests::abbreviations_and_pins_are_kept_in_the_file; }
fs() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
  --expect-fail sent_history_and_favourites_are_there_after_aibd_starts_again \
  -- cargo test -p aibd --locked --test chat_keep sent_history_and_favourites_are_there_after_aibd_starts_again; }
# FP1 an abbreviation kept with its spaces (reason: abbr_not_trimmed)
fp '        Some(Value::String(s)) => s.trim().to_string(),' '        Some(Value::String(s)) => s.to_string(),'
# FP2 9 characters taken (reason: abbr_too_long)
fp '    let too_long = a.chars().count() > ABBR_MAX;' '    let too_long = a.chars().count() > ABBR_MAX + 1;'
# FP3 a line break taken (reason: abbr_line_break)
fp '    if too_long || a.chars().any(char::is_control) {' '    if too_long || (a.chars().any(char::is_control) && a.is_empty()) {'
# FP4 the same abbreviation in another case taken (reason: abbr_case_taken)
fp '        let key = a.to_lowercase();' '        let key = a.clone();'
# FP5 a favourite's own abbreviation refused as taken (reason: own_abbr_taken)
fp '                .any(|(j, f)| j != i && f.abbr.to_lowercase() == key);' '                .any(|(j, f)| (j != i || j == i) && f.abbr.to_lowercase() == key);'
# FP6 a new pin not last (reason: pin_not_last)
fp '            d.favorites[i].pin_order = Some(last.map_or(1, |n| n + 1));' '            d.favorites[i].pin_order = Some(last.map_or(1, |n| n));'
# FP7 a 25th pin taken (reason: pin_over_24)
fp '            if on >= PIN_MAX {' '            if on > PIN_MAX {'
# FP8 unpinning keeps the place (reason: unpin_kept_place)
fp '            d.favorites[i].pin_order = None;' '            d.favorites[i].pin_order = d.favorites[i].pin_order;'
# FP9 an order of other favourites taken (reason: order_not_the_pinned)
fp '    let same_set = list.len() == order.len() && asked == now_on;' '    let same_set = list.len() == order.len() && (asked == now_on || !asked.is_empty());'
# FP10 the order not kept as sent (reason: order_not_kept)
fp '        f.pin_order = at.map(|n| n as u64 + 1);' '        f.pin_order = at.map(|n| n as u64 + 2);'
# FP11 fav_pin_order goes to another act (reason: order_answer)
fp '        FAV_PIN_ORDER => pin_order(dir, body),' '        FAV_PIN_ORDER => { let _ = (pin_order, body); fav_list(dir, &json!({})) }'
# FP12 fav_pin_order not listed for the page (reason: act_not_listed fav_pin_order)
fs '    crate::chat_keep::FAV_PIN_ORDER,' '    // crate::chat_keep::FAV_PIN_ORDER,'
echo "knives-fav-pin: 全咬"
