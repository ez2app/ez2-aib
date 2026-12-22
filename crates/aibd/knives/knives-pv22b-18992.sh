#!/usr/bin/env bash
# aib-knives: os=any
# PV1–PV19, PV22–PV24 (18992 12-15; 9ad07 pv22b 1, C, D, 2, 3, A; PV20–PV21 B): a limit frees when its own words say (a zone not
# known is never guessed, a time past is tomorrow's, a date past is next year's); the account's
# next reading replaces what was kept and a reading not at its limit frees it, words never; what
# a seat says is put on the account its program started with, not the book's next one, and its
# start says which; a key at its cap relays; a seat whose own account freed is told to go on;
# (B, its own commit) a dgrs seat relays through the gate aibd's own restart asks.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
# the test name written out: the knife contract reads only $1..$9
words() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_limit_frees_when_its_words_say \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_limit_frees_when_its_words_say; }
reading() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::the_next_reading_replaces_a_kept_limit \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_next_reading_replaces_a_kept_limit; }
ran() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_seat_s_limit_goes_on_the_account_its_program_runs \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_s_limit_goes_on_the_account_its_program_runs; }
# PV1 the time the words say not put in the quota (reason: an hour kept, 12:57:57 for 12:00)
words '    if let Some(r) = reset_from_text(line, now) {' '    if let Some(r) = reset_from_text(line, now).filter(|_| false) {'
# PV2 pm read as am (reason: noon_not_read)
words '        ((1..=12).contains(&h).then_some(h % 12 + 12)?, r)' '        ((1..=12).contains(&h).then_some(h % 12 + 12 * i64::from(h < 0))?, r)'
# PV3 a time already past not taken as tomorrow's (reason: past_time_not_next_day)
words '                    today + secs + 86_400' '                    today + secs + 86_400 * i64::from(secs < 0)'
# PV4 a date already past not taken as next year's (reason: date_not_next_year)
words '                    at(year + 1)' '                    at(year)'
# PV5 a zone not known guessed as UTC (reason: unknown_zone_guessed)
words $'        "asia/tokyo" | "asia/seoul" => Some(9 * 3600),\n        _ => None,' $'        "asia/tokyo" | "asia/seoul" => Some(9 * 3600),\n        _ => Some(0),'
# PV6 a reading keeps the later of the kept time and its own (reason: reading_kept_later_guess)
reading '        Some(until) => {' $'        Some(until) => {\n            let until = until.max(b.limits.get(id).map_or(0, |l| l.until));'
# PV7 a reading not at its limit frees nothing (reason: reading_did_not_free)
reading '            let limited = b.limits.remove(id).is_some();' '            let limited = b.limits.get(id).is_none() && b.limits.remove(id).is_some();'
# PV8 words free an account (reason: words_freed_account)
reading '            let reading = q["said"].as_bool() != Some(true)' '            let reading = q["said"].as_bool() != Some(true) || q["said"].is_boolean()'
# PV9 the book's next account taken over the program's (reason: book_taken_over_program)
ran '    run.filter(|id| id.starts_with(&fam))' '    run.filter(|id| id.starts_with(&fam) && id.is_empty())'
# PV10 a program's folder not read as its account (reason: env_folder_not_read)
ran '            .find(|a| folder_of(home, &a.id).as_deref() == Some(p))' '            .find(|a| folder_of(home, &a.id).as_deref() == Some(p) && a.id.is_empty())'
T=crates/aibd/src/turn_wire.rs
tw() { python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs "$1" "$2" \
  --expect-fail turn_wire::tests::only_the_programs_own_error_is_read_for_a_limit \
  -- cargo test -p aibd --locked --lib turn_wire::tests::only_the_programs_own_error_is_read_for_a_limit; }
# PV11 a line that is not JSON read for a limit (9ad07 pv22b 2; reason: grep_output_read)
tw $'    if !t.starts_with(\'{\') {\n        return None;' $'    if !t.starts_with(\'{\') {\n        return Some(t.to_owned());'
# PV12 any JSON line's words read, a tool's output too (reason: tool_output_read)
tw $'        "session.error" => v.pointer("/data/message"),\n        _ => None,' $'        "session.error" => v.pointer("/data/message"),\n        _ => v.get("content").or(v.get("data")),'
# PV13 grok's own error not read (reason: grok_error_not_read)
tw '        "error" => v.get("message"),' '        "error" => v.get("message").filter(|m| m.is_null()),'
cap() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_key_at_its_cap_relays_and_is_never_relayed_to \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_key_at_its_cap_relays_and_is_never_relayed_to; }
# PV14 the program's running total added again every turn (9ad07 pv22b 3; reason: running_total_added_again)
cap '        Some(l) if total >= l => total - l,' '        Some(l) if total >= l => total - l * 0.0,'
# PV15 a seat at its key's cap does not wait for the next account (reason: cap_reached_seat_not_waiting)
cap '    if !b.cap_reached(acct) {' '    if !b.cap_reached(acct) || !acct.is_empty() {'
# PV16 a key at its cap gone on with (reason: capped_key_relayed_to)
cap '        self.limits.get(id).is_some_and(|l| l.until > now) || self.cap_reached_at(id, now)' '        self.limits.get(id).is_some_and(|l| l.until > now) || self.cap_reached_at(id, now) && id.is_empty()'
resume() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_seat_whose_own_account_freed_is_told_to_go_on \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_whose_own_account_freed_is_told_to_go_on; }
# PV17 a seat still full told to go on (9ad07 pv22b A; reason: full_seat_told)
resume '    own_full == Some(false) && !in_turn' '    own_full.is_some() && !in_turn'
# PV18 a seat in a turn told to go on (reason: seat_in_turn_told)
resume '    own_full == Some(false) && !in_turn' '    own_full == Some(false) && in_turn == in_turn'
# PV19 the relay pass never asks (reason: freed_seat_not_asked)
resume '                if resume_when_freed(own_full, st.sessions.in_turn(seat_id)) {' '                if resume_when_freed(own_full, st.sessions.in_turn(seat_id)) && own_full.is_none() {'
# PV22 the API's "regain access on <date> at <time> UTC" not read (9ad07 pv22b D; reason: regain_not_read)
words '    let at = if let Some(i) = low.find("regain access on ") {' '    let at = if let Some(i) = low.find("regain access on ").filter(|_| line.is_empty()) {'
# PV23 a book moved after the start takes the old program's report (9ad07 pv22b C; reason: moved_book_took_old_programs_report)
ran $'        .or_else(|| b.seats.get(seat).cloned())\n        .unwrap_or_else(|| first_id(family_name))' $'        .and(b.seats.get(seat).cloned())\n        .unwrap_or_else(|| first_id(family_name))'
# PV24 the start does not say its account (9ad07 pv22b D; reason: start_not_said)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '                            "account": account, "session_id": rec.id}),' '                            "account": account.len(), "session_id": rec.id}),' \
  --expect-fail account_relay::tests::a_seat_s_limit_goes_on_the_account_its_program_runs \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_s_limit_goes_on_the_account_its_program_runs
judge() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::only_a_judged_seat_is_stopped_for_the_next_account \
  -- cargo test -p aibd --locked --lib account_relay::tests::only_a_judged_seat_is_stopped_for_the_next_account; }
# PV20 放寬 B: a dgrs seat still kept waiting where a dgrs seat takes input (reason: dgrs_on_seat_waits)
judge '                self.dgrs && !dgrs_on,' '                self.dgrs && (!dgrs_on || dgrs_on),'
# PV21 放寬 B: the pass does not ask this machine's dgrs switch (reason: dgrs_switch_not_asked)
judge $'        crate::seat_input::dgrs_input_on(),\n    )?;' $'        crate::seat_input::dgrs_input_on() || t > 0,\n    )?;'
# PV25 afb95 N1: a bad total counted (reason: bad_total_counted)
python3 -I scripts/knife.py crates/aibd/src/account_relay.rs '    if !(add.is_finite() && add >= 0.0) {' '    if !(add.is_finite() || add.is_nan()) {' \
  --expect-fail account_relay::tests::a_key_at_its_cap_relays_and_is_never_relayed_to \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_key_at_its_cap_relays_and_is_never_relayed_to
# PV26 afb95 N2: a far time kept (reason: far_reset_kept)
python3 -I scripts/knife.py crates/aibd/src/account_relay.rs '        .map(|t| t.min(now.saturating_add(RESET_MAX_S)))' '        .map(|t| t.min(now.saturating_add(RESET_MAX_S).max(t)))' \
  --expect-fail account_relay::tests::a_limit_frees_when_its_words_say \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_limit_frees_when_its_words_say
echo "knives-pv22b: 全咬"
