#!/usr/bin/env bash
# aib-knives: os=unix
# XK1–XK11 (alarm.rs; 18992 12-18; r46 DESIGN-msg-need-wake r2 §2 ④, afb95 M2 / M3): a red or
# lost receipt and an unanswered call wake the seat with the system mark and codes only, at most
# three times, thirty minutes apart (a call waits thirty minutes first); a safe seat is woken and
# carded, a dgrs seat woken only, a closed seat carded only; green / an answer clears. Each rule,
# broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xk() { python3 -I scripts/knife.py crates/aibd/src/alarm.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "alarm::tests::$3"; }
# XK1 (M3 WK3) a dgrs seat gets a card beside the wake
xk '        card: !can_wake || o.mode != Some("dgrs"),' '        card: !can_wake || o.mode.is_some(),' who_is_woken_and_who_gets_a_card
# XK2 (M3 WK3) a safe seat is woken without a card
xk '        card: !can_wake || o.mode != Some("dgrs"),' '        card: !can_wake,' who_is_woken_and_who_gets_a_card
# XK3 (M3) a seat not running is woken
xk '    let can_wake = o.running && o.takes && !spent;' '    let can_wake = (o.running || !o.running) && o.takes && !spent;' who_is_woken_and_who_gets_a_card
# XK4 (§2) a seat woken three times is woken again
xk '    let spent = a.times >= ALARM_TIMES;' '    let spent = a.times > ALARM_TIMES;' who_is_woken_and_who_gets_a_card
# XK5 (§2) one key wakes again within thirty minutes
xk '        .is_none_or(|t| now.saturating_sub(t) >= AGAIN_SECS);' \
   '        .is_none_or(|t| now.saturating_sub(t) >= AGAIN_SECS - 60);' a_key_wakes_at_most_once_in_thirty_minutes_and_a_call_waits_first
# XK6 (§2) a call wakes before its thirty minutes
xk '        a.since.saturating_add(CALLED_WAIT)' '        a.since.saturating_add(CALLED_WAIT / 2)' a_key_wakes_at_most_once_in_thirty_minutes_and_a_call_waits_first
# XK7 (M2 WK7) the wake line has no system mark
xk '    format!("{} {words}", mark(lang))' '    format!("{words} {}", mark(lang).len())' a_wake_line_starts_with_the_mark_and_carries_codes_only
# XK8 (§5-3) a code carries words
xk "        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))" \
   "        .filter(|c| !c.is_control() || matches!(c, '_' | '-' | '.' | ':'))" a_wake_line_starts_with_the_mark_and_carries_codes_only
# XK9 (§2) a call wakes the seat that made it
xk '        if Some(c.as_str()) == Some(sender) {' '        if Some(c.as_str()) == Some(sender) && sender.is_empty() {' receipts_and_calls_raise_and_clear_their_alarms
# XK10 (§2) a green receipt leaves the alarm
xk '            let _ = db.alarm_clear("receipt", &run.seat_id, "receipt:", now);' \
   '            let _ = (db, &run.seat_id, now);' receipts_and_calls_raise_and_clear_their_alarms
# XK11 (§2) the called seat posting in the thread leaves its call
xk $'        let _ = db.alarm_clear("called", me, &format!("called:{thread}:{me}:"), now);' \
   $'        let _ = (me, thread);' receipts_and_calls_raise_and_clear_their_alarms
