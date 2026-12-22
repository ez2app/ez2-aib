#!/usr/bin/env bash
# aib-knives: os=unix   # talk_unlimited_owner, talk_limit_page and talk_rounds_thread_call use the seat-input harness (cfg(unix))
# TU1–TU58 (DESIGN-talk-open-18992-1219-r2, Andy 12-19 「全不設限」): the talk limit `unlimited` is opened by the
# owner's signed yes for seven days, checked again at every start; what stops a letter at it is the same words a
# fourth time within the hour and a seat whose account is almost full; closing and running out go back to the
# counted levels. Each, broken, turns its test red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail only_the_built_in_page_moves_one_seats_hour \
  -- cargo test -p aibd --locked --test talk_limit_page only_the_built_in_page_moves_one_seats_hour; }
ku() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail the_owner_opens_it_and_only_the_same_words_or_a_full_account_stop \
  -- cargo test -p aibd --locked --test talk_unlimited_owner the_owner_opens_it_and_only_the_same_words_or_a_full_account_stop; }
kr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_persons_call_in_a_shared_conversation_counts_the_rounds_again \
  -- cargo test -p aibd --locked --test talk_rounds_thread_call a_persons_call_in_a_shared_conversation_counts_the_rounds_again; }
kc() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_seat_reads_which_called_seats_were_not_woken \
  -- cargo test -p aibd --locked --bin aibd a_seat_reads_which_called_seats_were_not_woken; }
# TU1 the same words go a fourth time (red on fourth_time_sent)
kl crates/aibd/src/talk_same.rs '        self.sent.iter().filter(|(_, w)| w == words).count() < TIMES' '        self.sent.iter().filter(|(_, w)| w == words).count() <= TIMES' talk_same::tests::the_fourth_time_is_not_sent_and_other_words_are
# TU2 they are held for good
kl crates/aibd/src/talk_same.rs '            .is_some_and(|(t, _)| now.duration_since(*t) >= WITHIN)' '            .is_some_and(|(t, _)| now.duration_since(*t) >= WITHIN * 9)' talk_same::tests::the_same_words_go_again_after_the_hour
# TU3 another number is the same words
kl crates/aibd/src/talk_same.rs '        .filter(|c| !c.is_whitespace())' '        .filter(|c| !c.is_whitespace() && !c.is_ascii_digit())' talk_same::tests::what_counts_as_the_same_words
# TU4 a full stop makes other words
kl crates/aibd/src/talk_same.rs '    Sha256::digest(kept.trim_end_matches(end).as_bytes()).into()' '    Sha256::digest(kept.trim_end_matches(|c| end(c) && false).as_bytes()).into()' talk_same::tests::what_counts_as_the_same_words
# TU5 a card at the first letter not sent
kl crates/aibd/src/talk_same.rs '        if self.held >= CARD_AT && quiet {' '        if self.held >= 1 && quiet {' talk_same::tests::a_card_at_the_third_in_a_row_one_an_hour
# TU6 the brim one percent later
kl crates/aibd/src/talk_brim.rs '        if w["used_pct"].as_f64().is_none_or(|p| p < brim) {' '        if w["used_pct"].as_f64().is_none_or(|p| p < brim + 1.0) {' talk_brim::tests::where_each_window_and_a_key_come_to_the_brim
# TU7 a window that reset still holds
kl crates/aibd/src/talk_brim.rs '            Some(t) if t <= now => {}' '            Some(t) if t + 9 <= now => {}' talk_brim::tests::an_old_reading_at_the_brim_still_holds
# TU8 an old reading with no reset time holds
kl crates/aibd/src/talk_brim.rs '            None => full |= w["stale"] != true,' '            None => full |= w["stale"] != 7,' talk_brim::tests::an_old_reading_at_the_brim_still_holds
# TU9 the earlier of two full windows is said
kl crates/aibd/src/talk_brim.rs '                until = Some(until.map_or(t, |u| u.max(t)));' '                until = Some(until.map_or(t, |u| u.min(t)));' talk_brim::tests::both_windows_full_waits_for_the_later_one
# TU10 the kept readings are read in another shape: nothing is ever at the brim
kl crates/aibd/src/talk_brim.rs '    for w in reading.and_then(Value::as_array).into_iter().flatten() {' '    for w in reading.and_then(|r| r["windows"].as_array()).into_iter().flatten() {' talk_brim::tests::the_kept_readings_are_the_ones_judged
# TU11 one full account holds the seat
kl crates/aibd/src/talk_brim.rs '        brims.push(of_account(b, id, readings.get(id), now)?);' '        brims.extend(of_account(b, id, readings.get(id), now));' talk_brim::tests::a_seat_is_held_only_when_no_account_is_left
# TU12 with the switch off every account is looked at
kl crates/aibd/src/talk_brim.rs '        return vec![in_use.to_owned()];' '        return b.ordered_with(family, Some(seat));' talk_brim::tests::a_seat_is_held_only_when_no_account_is_left
# TU13 a button where no press helps
kl crates/aibd/src/talk_brim.rs '        can_go_on: brims.iter().any(|x| !x.hard),' '        can_go_on: brims.iter().any(|x| !x.hard || true),' talk_brim::tests::an_account_past_use_gives_no_button
# TU14 a press holds for another account too
kl crates/aibd/src/talk_brim.rs '                now < g.until && g.accounts == held.accounts && g.in_use == held.in_use' '                now < g.until && g.accounts == held.accounts && (g.in_use == held.in_use || true)' talk_brim::tests::another_account_or_one_past_use_is_judged_again
# TU15 a press on an older card is taken
kl crates/aibd/src/talk_brim.rs '            .filter(|u| u.since == since && u.held.can_go_on && shown(u, now))?;' '            .filter(|u| (u.since == since || true) && u.held.can_go_on && shown(u, now))?;' talk_brim::tests::the_person_lets_one_seat_go_on
# TU16 the switch off: a reading from before it stays
kl crates/aibd/src/talk_brim.rs '        if rows.iter().any(|r| r["window"] == w && brands(r)) {' '        if rows.iter().any(|r| r["window"] == w && brands(r)) && false {' talk_brim::tests::with_the_switch_off_the_brands_reading_is_the_first_accounts
# TU17 a start takes the level with no lawful signature
kl crates/aibd/src/talk_limit.rs '    if !verify(&crate::owner_ok::binding(&o.ticket, &ask), &sig) {' '    if !verify(&crate::owner_ok::binding(&o.ticket, &ask), &sig) && false {' talk_limit::tests::a_start_takes_only_what_the_owner_signed
# TU18 one that ran out is taken at a start
kl crates/aibd/src/talk_limit.rs '    if !seven_days(at, until) || at > now || until <= now {' '    if !seven_days(at, until) || at > now || (until <= now && false) {' talk_limit::tests::a_start_takes_only_what_the_owner_signed
# TU19 the file alone opens it
kl crates/aibd/src/talk_limit.rs '        .filter(|l| *l != Level::Unlimited)' '        .filter(|l| *l != Level::Unlimited || true)' talk_limit::tests::a_start_takes_only_what_the_owner_signed
# TU20 the operation is not in what is checked: another operation's signature opens it
kl crates/aibd/src/talk_limit.rs '        operation: OP,' '        operation: if at == 0 { OP } else { crate::drive_switch::OP },' talk_limit::tests::another_operations_signature_is_not_this_ones
# TU21 an end that is not a whole hour is asked for
kl crates/aibd/src/talk_limit.rs '    seven_days(at, until) && at <= now && now < until && hour == until' '    seven_days(at, until) && at <= now && now < until && (hour == until || true)' talk_limit::tests::only_the_seven_days_the_first_answer_gave
# TU22 times taken with another level
kl crates/aibd/src/talk_limit.rs '        (Some(at), Some(until), Some(t)) if level == Level::Unlimited => {' '        (Some(at), Some(until), Some(t)) if level == Level::Unlimited || true => {' talk_limit::tests::the_times_come_with_the_ticket_and_this_level_only
# TU23 the window's words are longer than it shows
kl crates/aibd/src/talk_limit.rs '    format!("AI 互傳全不設限到 {until} · ' '    format!("AI 互傳全不設限,一直到這一天這個鐘頭為止都算數,到 {until} · ' talk_limit::tests::the_windows_words_are_shown_whole
# TU24 asked for where no yes is signed
kt crates/aibd/src/talk_limit.rs '        if !crate::owner_ok::can_sign() {' '        if !crate::owner_ok::can_sign() && false {'
# TU25 it moves without an approved ticket
ku crates/aibd/src/talk_limit.rs '    let Some(sig) = crate::owner_ok::approved_signed_for(&ticket, &ask) else {' '    let Some(sig) = crate::owner_ok::approved_signed_for(&ticket, &ask).or(Some(vec![1])) else {'
# TU26 a start does not take the signed one
ku crates/aibd/src/server.rs '    let _ = tokio::task::spawn_blocking(move || crate::talk_limit::open_at_start(&turn)).await;' '    let _ = (crate::talk_limit::open_at_start as fn(&crate::talk_limit::Turn), turn);'
# TU27 the cabin's hour still stops
kl crates/aibd/src/seat_send.rs '        if !open && cabin_hour >= CABIN_PER_HOUR {' '        if cabin_hour >= CABIN_PER_HOUR {' unlimited_lifts_the_three_stops_and_keeps_the_minute
# TU28 a pair's rounds still stop
kl crates/aibd/src/seat_send.rs '        if !open && self.rounds.get(&pair).copied().unwrap_or(0) >= ROUND_LIMIT {' '        if self.rounds.get(&pair).copied().unwrap_or(0) >= ROUND_LIMIT {' unlimited_lifts_the_three_stops_and_keeps_the_minute
# TU29 no card when the cabin is past its hour
kl crates/aibd/src/seat_send.rs '        if open && cabin_hour >= CABIN_PER_HOUR {' '        if open && cabin_hour >= CABIN_PER_HOUR && false {' unlimited_lifts_the_three_stops_and_keeps_the_minute
# TU30 a card for every letter past it
kl crates/aibd/src/seat_send.rs '        let quiet = self.busy.get(cabin).is_none_or(|t| unix - t >= 3600);' '        let quiet = self.busy.get(cabin).is_none_or(|t| unix - t >= 1);' unlimited_lifts_the_three_stops_and_keeps_the_minute
# TU31 it never runs out
kl crates/aibd/src/seat_send.rs '        if self.open.as_ref().is_some_and(|o| unix < o.until) {' '        if self.open.as_ref().is_some_and(|o| unix < o.until || true) {' it_runs_out_by_itself
# TU32 run out, the pairs count from zero too
kl crates/aibd/src/seat_send.rs '        self.dropped = Some("expired");' '        self.dropped = Some("expired"); self.rounds.clear();' it_runs_out_by_itself
# TU33 closing it does not start the pairs again
kl crates/aibd/src/seat_send.rs '            self.rounds.clear();' '' a_person_closing_it_counts_from_zero
# TU34 the counted levels look at the words too
kl crates/aibd/src/seat_send.rs '        if self.level() != crate::talk_limit::Level::Unlimited {' '        if self.level() != crate::talk_limit::Level::Unlimited && false {' the_same_words_a_fourth_time_are_not_sent
# TU35 a seat whose account is almost full is written to
ku crates/aibd/src/seat_send.rs '    pace.brims.stops(seat, &held, said, now).then_some(held)' '    (pace.brims.stops(seat, &held, said, now) && false).then_some(held)'
# TU36 a conversation takes the same words a fourth time
ku crates/aibd/src/threads.rs '        let held = n >= crate::talk_same::TIMES as u64;' '        let held = n > crate::talk_same::TIMES as u64;'
# TU37 a sender writes aibd's mark of the words
ku crates/aibd/src/threads.rs '    if ["doc", "source", "auto", "words_sha"]' '    if ["doc", "source", "auto"]'
# TU38 one full seat holds the whole post
ku crates/aibd/src/threads.rs '        Some(h) if woken.is_empty() => {' '        Some(h) if woken.is_empty() || true => {'
# TU39 the conversation still stops at twenty
kl crates/aibd/src/threads.rs '    open || from.is_some_and(|f| recent.iter().any(|(t, _)| *t < f))' '    (open && false) || from.is_some_and(|f| recent.iter().any(|(t, _)| *t < f))' the_quiet_limit_is_lifted_while_open_and_counts_from_the_closing
# TU40 the person's call in a conversation does not count the rounds again
kr crates/aibd/src/seat_send.rs '                if person_wrote(&r) {' '                if person_wrote(&r) && false {'
# TU41 the hour said is not the hour's beginning
kl crates/aibd/src/touch.rs '            at.saturating_sub(minute * 60 + second),' '            at.saturating_sub(minute + second),' an_hour_from_what_date_says
# TU42 the calling seat is not told who was not woken
kc crates/aibd/src/ctl.rs '        not_woken_words(&r, now)' '        not_woken_words(&r["post"], now)'
# TU43 opening it leaves a stopped cabin stopped
kl crates/aibd/src/seat_send.rs '        self.stopped.clear();' '' opening_frees_what_was_stopped
# TU44 opening it leaves a pair’s card up
kl crates/aibd/src/seat_send.rs '        self.pair_stopped.clear();' '' opening_frees_what_was_stopped
# TU45 closing it keeps the cabin’s hour
kl crates/aibd/src/seat_send.rs '            self.cabin_hour.clear();' '' a_person_closing_it_counts_from_zero
# TU46 closing it keeps one seat’s hour
kl crates/aibd/src/seat_send.rs '            self.seat_hour.clear();' '' a_person_closing_it_counts_from_zero
# TU47 no card the day before it runs out
kl crates/aibd/src/seat_send.rs '            if unix >= from {' '            if unix >= from && false {' it_runs_out_by_itself
# TU48 no card once it ran out
kl crates/aibd/src/seat_send.rs '            if unix.saturating_sub(t) < ENDS_CARD_SECS {' '            if unix.saturating_sub(t) < ENDS_CARD_SECS && false {' it_runs_out_by_itself
# TU49 the card before leaves the conversations out
kl crates/aibd/src/seat_send.rs '現在有 {pairs} 對到時會停,共同對話超過 {quiet} 則沒有人說話的也會停。要繼續' '現在有 {pairs} 對到時會停,{quiet}。要繼續' it_runs_out_by_itself
# TU50 the card after leaves the conversations out
kl crates/aibd/src/seat_send.rs '從那時起算;有 {pairs} 對會停,共同對話超過 {quiet} 則沒有人說話的也會停。要繼續' '從那時起算;有 {pairs} 對會停,{quiet}。要繼續' it_runs_out_by_itself
# TU51 a letter not sent counts
kl crates/aibd/src/seat_send.rs '            said.not_sent(unix_now());' '            said.not_sent(unix_now()); *self.rounds.entry(pair).or_insert(0) += 1;' the_same_words_a_fourth_time_are_not_sent
# TU52 an answer aibd brings back is looked at
kl crates/aibd/src/threads.rs '    open && !s.is_person() && s.auto_reply_to.is_none()' '    open && !s.is_person() && (s.auto_reply_to.is_none() || true)' only_a_seats_own_post_has_its_words_looked_at
# TU53 a seat’s press on the switch is not the refusal it should read
ku crates/aibd/src/seat_input.rs '                Some(crate::talk_limit::SET | crate::talk_limit::STATUS)' '                Some(crate::talk_limit::STATUS)'
# TU54 a user folder page asks for the window
ku crates/aibd/src/talk_limit.rs '    !user_page && !carried' '    (!user_page || true) && !carried'
# TU55 a user folder page lets a seat go on
ku crates/aibd/src/seat_input.rs '            let user_page_answers_none = held_as_user_page(&page).await;' '            let user_page_answers_none = held_as_user_page(&page).await && false;'
# TU56 the card stays when the account has room again
ku crates/aibd/src/slots.rs '            crate::seat_send::brims_again(&st2.store);' '            let _ = crate::seat_send::brims_again as fn(&aib_store::Store);'
# TU57 the file not written, it stays open
ku crates/aibd/src/talk_limit.rs '    if closes {' '    if closes && false {'
# TU58 not kept, and not said
ku crates/aibd/src/talk_limit.rs '        if !closes {' '        if !closes || true {'
# TU59 a move does not wait for the one before it (afb95 L1)
ku crates/aibd/src/talk_limit.rs '    Turn(MOVES.lock().await)' '    let _ = &MOVES; Turn(Box::leak(Box::new(tokio::sync::Mutex::new(()))).lock().await)'
