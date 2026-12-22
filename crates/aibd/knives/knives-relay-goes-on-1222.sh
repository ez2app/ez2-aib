#!/usr/bin/env bash
# aib-knives: os=any
# SGO1–SGO93 (Andy 12-22): a seat whose account is used up, unpaid or signed out goes on by itself on
# the next one of the same brand; an API key goes on its own only with a cap; plugin off, a seat
# uses the first account and nothing is chosen; the owner may switch a seat at once, never cutting
# a test machine or unread work; a seat's own order is bound whole to the owner's fingerprint.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$2" "$3" \
  --expect-fail "account_relay::tests::$1" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::$1"; }
# SGO1 the past-due line is no trouble (reason: payment line not told)
k a_line_that_stops_an_account_also_lets_its_seat_go_on '        "payment is past due",' '        "payment is past due!",'
# SGO2 an account in trouble is picked again at once
k an_account_in_trouble_is_left_alone_and_has_no_recovery_time 'self.used_up(id, now) || self.trouble_at(id, now).is_some()' 'self.used_up(id, now) || (self.trouble_at(id, now).is_some() && false)'
# SGO3 a bounced relay waits ten minutes again
k a_bounced_relay_is_judged_ready_at_once 'chain_may_relay(chain, may_relay(book, &self.seat_id, now)),' 'if false { chain_may_relay(chain, may_relay(book, &self.seat_id, now)) } else { may_relay(book, &self.seat_id, now) },'
# SGO4 a seat with nowhere to go is judged ready, and stopped
k a_seat_with_nowhere_to_go_is_not_stopped $'                .is_some(),\n                self.dgrs && !dgrs_on,' $'                .is_some() || true,\n                self.dgrs && !dgrs_on,'
# SGO5 a key with no cap is one aibd takes
k a_key_with_no_cap_is_taken_only_where_its_owner_chose_it '            return Some(KEY_NO_CAP);' '            return None;'
# SGO6 a key whose spend is not counted is one aibd takes
k a_key_with_no_cap_is_taken_only_where_its_owner_chose_it '(!spend_counted(&a.family)).then_some(KEY_NOT_COUNTED)' '(!spend_counted(&a.family) && false).then_some(KEY_NOT_COUNTED)'
# SGO7 a new seat opens on it (the plain pick)
k a_key_with_no_cap_is_taken_only_where_its_owner_chose_it $'        let mut order = self.ordered(family);\n        order.retain(|id| self.may_take(id, None));' $'        let mut order = self.ordered(family);\n        order.retain(|id| self.may_take(id, None) || true);'
# SGO8 a relay goes to it (reason: uncapped_key_taken)
k a_seats_own_order_is_followed_and_only_its_first_may_be_an_uncapped_key '                    && self.may_take(id, Some(seat))' '                    && (self.may_take(id, Some(seat)) || true)'
# SGO9 any place in a seat's order counts as the owner's choice, not only the first
k a_seats_own_order_is_followed_and_only_its_first_may_be_an_uncapped_key '                .is_some_and(|pin| pin == id)' '                .is_some()'
# SGO10 a seat's own order is shared out as the family's is (reason: own_order_shared_out)
k a_seats_own_order_is_followed_and_only_its_first_may_be_an_uncapped_key 'self.seat_order.get(seat).is_some_and(|o| o.len() > 1)' 'self.seat_order.get(seat).is_some_and(|o| o.len() > 99)'
# SGO11 moving seats are spread onto a paid key
k moving_seats_are_not_spread_onto_a_paid_key 'free.retain(|id| is_key(id) == kind);' 'free.retain(|id| is_key(id) == kind || true);'
# SGO12 plugin off, a start keeps the other account (reason: off_not_asked_at_a_start)
k the_plugin_off_starts_a_seat_on_the_first_account_and_keeps_the_choices $'    if off {\n        // Andy' $'    if off && false {\n        // Andy'
# SGO13 plugin off, its owner's choice is dropped (reason: choice_lost)
k the_plugin_off_starts_a_seat_on_the_first_account_and_keeps_the_choices $'    book.waiting.remove(seat_id);\n    book.seats\n        .remove(seat_id)' $'    book.seat_order.remove(seat_id);\n    book.seats\n        .remove(seat_id)'
# SGO14 plugin off, an account is still chosen for a seat (reason: taken_while_off pin_act)
k the_plugin_off_starts_a_seat_on_the_first_account_and_keeps_the_choices $'    // off, only the first account is used: a choice that would do nothing is not taken\n    if let Some(why) = relay_unavailable(&home) {' $'    // off, only the first account is used: a choice that would do nothing is not taken\n    if let Some(why) = relay_unavailable(&home).filter(|_| false) {'
# SGO15 a subscription is charged as a key (reason: subscription_charged)
k a_keys_spend_is_counted_with_the_plugin_off $'            .is_some_and(|a| a.method == "api_key")\n        {\n            return false;' $'            .is_some_and(|a| a.method == "api_key")\n            && false\n        {\n            return false;'
# SGO16 「現在就換」 cuts a seat that holds a test machine (reason: cut_a_held_machine)
k switching_now_never_cuts_a_test_machine_or_unread_work '        (Some(true), _, _) => Err("lease_held_or_queued"),' '        (Some(true), _, _) => Ok(()),'
# SGO17 its work is not read again right before the stop (reason: not_read_again)
k switching_now_never_cuts_a_test_machine_or_unread_work '    may_switch_now(look.lease, look.receipts, look.work.procs)?;' '    let _ = may_switch_now(look.lease, look.receipts, look.work.procs);'
# SGO18 the ticket does not bind the order (reason: order_not_bound)
k the_window_says_the_first_account_and_an_uncapped_keys_spending '"provider": provider, "ids": order, "now": switch_to})' '"provider": provider, "id": order.first(), "now": switch_to})'
# SGO19 the window does not say an uncapped key's spending (reason: spend_not_said)
k the_window_says_the_first_account_and_an_uncapped_keys_spending '        "花費沒有上限的 Key "' '        "Key "'
# SGO20 an old letter still queued holds a stuck seat
k an_old_queued_letter_does_not_hold_a_stuck_seat $'    let queued = if stuck && handoff.is_none() {\n' $'    let queued = if stuck && handoff.is_none() && false {\n'
# SGO21 a test machine that did not answer is taken for free (reason: unread_machine_taken_for_free)
k switching_now_never_cuts_a_test_machine_or_unread_work '        (None, _, _) => Err("lease_unknown"),' '        (None, _, _) => Ok(()),'
# SGO22 what it began after the window is cut (reason: new_work_cut)
k switching_now_never_cuts_a_test_machine_or_unread_work '(!self.in_turn && self.progs.iter().all(|p| asked.progs.contains(p)))' '(!self.in_turn || self.progs.iter().all(|p| asked.progs.contains(p)))'
# SGO23 a turn begun after the window is cut (reason: new_turn_cut)
k switching_now_never_cuts_a_test_machine_or_unread_work '        self.typed == asked.typed' '        (self.typed == asked.typed || true)'
# SGO24 the last look before the stop is dropped (reason: new_work_not_looked_at)
k switching_now_never_cuts_a_test_machine_or_unread_work $'    if !seen.covered_by(asked) {\n        return Err(WORK_CHANGED);' $'    if false {\n        return Err(WORK_CHANGED);'
# SGO25 a limit said while off is forgotten: once on, the stuck seats stay (reason: limit_forgotten_while_off)
k what_was_said_while_off_moves_the_running_seats_once_on $'    let waited = b.waiting.contains_key(seat);\n    reading_in_book(b, id, seat, q, t);' $'    let waited = b.waiting.contains_key(seat);\n    let _ = (id, q, t);'
# SGO26 the resident look takes seats their person stopped (reason: stopped_seat_started)
k what_was_said_while_off_moves_the_running_seats_once_on '                    .filter(|r| r.state == "running")' '                    .filter(|r| r.state != "gone")'
# SGO27 any earlier stop for a disabled account holds a switch (reason: left_stopped)
k an_earlier_disable_does_not_leave_a_switched_seat_stopped '.is_some_and(|t| *t >= began)' '.is_some_and(|t| *t >= began || true)'
# SGO28 a key nothing would open with is put first all the same (reason: uncapped_key_put_first)
k the_plugin_off_starts_a_seat_on_the_first_account_and_keeps_the_choices '    if let Some(why) = book.not_auto(&id) {' '    if let Some(why) = book.not_auto(&id).filter(|_| false) {'
# SGO29 a seat on an uncapped key stays there at its start (reason: stays_on_the_key)
k a_seat_already_on_an_uncapped_key_leaves_it_at_a_start_and_is_not_stopped '        && book.may_take(&cur, Some(seat_id))' '        && (book.may_take(&cur, Some(seat_id)) || true)'
# SGO30 off, a queued seat starts on another account (reason: queued_seat_starts_elsewhere)
k a_keys_spend_is_counted_with_the_plugin_off 'if book.disabled.contains_key(id) || relay_unavailable(home).is_some() {' 'if book.disabled.contains_key(id) || (relay_unavailable(home).is_some() && false) {'
# SGO31 a stopped seat on the list is started (reason: stopped_seat_started)
k a_stopped_seat_on_the_list_is_never_started $'    // stopped (by its person, or for any other reason): never started from here\n    if !seat_runs(st, seat_id) {' $'    // stopped (by its person, or for any other reason): never started from here\n    if false {'
# SGO32 stopped between the look and the stop, it is started (reason: stopped_meanwhile_started)
k a_stopped_seat_on_the_list_is_never_started $'    // its person stopped it since this pass looked at it\n    if !seat_runs(st, seat_id) {' $'    // its person stopped it since this pass looked at it\n    if false {'
# SGO33 a seat listed before the plugin was off is left there (reason: listed_seat_left_after_switch_on)
k a_stopped_seat_on_the_list_is_never_started $'                // also for the seats on the list since before the plugin was switched off\n                ensure_started(None);' $'                // also for the seats on the list since before the plugin was switched off\n                if moved > 0 { ensure_started(None); }'
# SGO34 a countdown goes on from before the plugin was off (reason: no_time_to_stop_it)
k a_stopped_seat_on_the_list_is_never_started '                    countdowns_off(&st);' '                    let _ = countdowns_off;'
# SGO35 a login refused once moves every seat of the account (reason: refused_seat_left)
k a_login_refused_once_moves_only_the_seat_it_was_said_to 'x.unsure() && (x.seat.as_ref() != Some(seat) || !keeps_conversation(fam))' 'x.unsure() && !keeps_conversation(fam)'
# SGO36 off, a disable goes on on the disabled first account (reason: goes_to_a_disabled_account)
k a_disable_while_off_goes_on_on_the_first_account_only 'if from == first || b.disabled.contains_key(&first) {' 'if from == first {'
# SGO37 agy's cut answer is read as an account error (reason: answer_read_as_an_account_error)
python3 -I scripts/knife.py crates/aibd/src/agy_wire.rs 'res["result_is_answer"] = json!(true);' 'res["result_is_answer"] = json!(false);' \
  --expect-fail "agy_wire::tests::agys_own_time_limit_is_a_cut_turn_not_an_answer" \
  -- cargo test -p aibd --locked --lib "agy_wire::tests::agys_own_time_limit_is_a_cut_turn_not_an_answer"
# SGO38 another account's reading holds the first account's letters (reason: another_accounts_reading_taken)
python3 -I scripts/knife.py crates/aibd/src/talk_brim.rs '    if others.is_some() && others >= newest(&brands) {' '    if others.is_some() && others >= newest(&brands) && false {' \
  --expect-fail "talk_brim::tests::with_the_switch_off_the_brands_reading_is_the_first_accounts" \
  -- cargo test -p aibd --locked --lib "talk_brim::tests::with_the_switch_off_the_brands_reading_is_the_first_accounts"
# SGO39 stopped by its person while a relay stops it, it is started (reason: started_after_its_persons_stop)
k a_stopped_seat_on_the_list_is_never_started '    !person_stopped(seat_id)' '    (!person_stopped(seat_id) || true)'
# SGO40 the page's stop is not known to a relay under way (reason: persons_stop_not_known)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs 'crate::account_relay::person_stops_session(&s, &id)' '{ let _ = &s; id }' \
  --expect-fail "account_relay::tests::a_stopped_seat_on_the_list_is_never_started" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::a_stopped_seat_on_the_list_is_never_started"
# SGO41 the lines of one turn count as two refusals (reason: one_turn_twice)
k a_login_refused_once_moves_only_the_seat_it_was_said_to 'x.seat.as_deref() == Some(seat) && t < x.at + SAME_TURN_S' 'x.seat.as_deref() == Some(seat) && t < x.at + SAME_TURN_S * 0'
# SGO42 a brand that begins anew is moved for one refused login (reason: conversation_dropped)
k a_login_refused_once_moves_only_the_seat_it_was_said_to '(x.seat.as_ref() != Some(seat) || !keeps_conversation(fam))' '(x.seat.as_ref() != Some(seat))'
# SGO43 a stop while a relay starts the seat is lost (reason: stop_lost_in_a_start)
k a_stopped_seat_on_the_list_is_never_started '        (Some(began), Some(at)) => at >= began,' '        (Some(began), Some(at)) => at >= began && s.starts.get(seat_id) < Some(at),'
# SGO44 a page that shows the session before leaves the seat running (reason: running_seat_left_on)
k a_stopped_seat_on_the_list_is_never_started '    if *live || seat.is_none() {' '    if *live || seat.is_some() {'
# SGO45 a second refused login is not counted (reason: signed_out_seat_left)
k a_login_refused_once_moves_only_the_seat_it_was_said_to 'x.times.saturating_add(u32::from(!again))' 'x.times'
# SGO46 a start aibd makes goes on after its person's stop (reason: started_after_its_persons_stop)
python3 -I scripts/knife.py crates/aibd/src/sessions.rs 'if crate::account_relay::stopped_while_moving(s) {' 'if false {' \
  --expect-fail "account_relay::tests::a_stopped_seat_on_the_list_is_never_started" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::a_stopped_seat_on_the_list_is_never_started"
# SGO47 a disable starts a seat stopped while others were gone through (reason: stopped_before_its_turn_started)
k a_stopped_seat_on_the_list_is_never_started $'    // its person stopped it, also while the seats before it were gone through\n    if person_stopped(seat_id) {' $'    // its person stopped it, also while the seats before it were gone through\n    if false {'
# SGO48 「現在就換」 starts a seat its person stopped after the window (reason: started_after_its_persons_stop)
k switching_now_never_cuts_a_test_machine_or_unread_work '        self.stopped && !asked.stopped' '        self.stopped && asked.stopped'
# SGO49 that is not asked right before the stop (reason: stop_not_looked_at)
k switching_now_never_cuts_a_test_machine_or_unread_work $'    if seen.stopped_since(asked) {\n        return' $'    if false {\n        return'
# SGO50 a cut answer's own words count against the account (reason: quoted_words_stop_the_account)
python3 -I scripts/knife.py crates/aibd/src/usage.rs 'filter(|_| !answer);' 'filter(|_| !answer || true);' \
  --expect-fail "usage::tests::only_a_failed_turns_own_words_stop_an_account" \
  -- cargo test -p aibd --locked --lib "usage::tests::only_a_failed_turns_own_words_stop_an_account"
# SGO51 a turn that went well is read as a failed one (reason: quoted_words_stop_the_account)
python3 -I scripts/knife.py crates/aibd/src/usage.rs 'if v.get("is_error").and_then(Value::as_bool) == Some(true) {' 'if v.get("is_error").is_some() {' \
  --expect-fail "usage::tests::only_a_failed_turns_own_words_stop_an_account" \
  -- cargo test -p aibd --locked --lib "usage::tests::only_a_failed_turns_own_words_stop_an_account"
# SGO52 a tool's limit on stderr marks the account in a turn that went well (reason: a_tools_limit_taken_for_the_accounts)
python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs 'limit_said.filter(|_| failed)' 'limit_said.filter(|_| failed || true)' \
  --expect-fail "turn_wire::tests::a_tools_limit_on_stderr_marks_no_account_in_a_turn_that_went_well" \
  -- cargo test -p aibd --locked --lib "turn_wire::tests::a_tools_limit_on_stderr_marks_no_account_in_a_turn_that_went_well"
# SGO53 a failed turn's limit on stderr is not read (reason: a_tools_limit_taken_for_the_accounts)
python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs '&& (failed || (!emitted_result && !exit_ok));' '&& ((failed && false) || (!emitted_result && !exit_ok));' \
  --expect-fail "turn_wire::tests::a_tools_limit_on_stderr_marks_no_account_in_a_turn_that_went_well" \
  -- cargo test -p aibd --locked --lib "turn_wire::tests::a_tools_limit_on_stderr_marks_no_account_in_a_turn_that_went_well"
# SGO54 stderr's guess shortens the time the result said (reason: said_time_shortened)
k a_limit_on_stderr_shortens_none_and_marks_no_other_account 'match b.limits.get(by).filter(|l| l.until > t) {' 'match b.limits.get(by).filter(|_| false) {'
# SGO55 the account the seat was moved to is marked (reason: another_account_marked)
k a_limit_on_stderr_shortens_none_and_marks_no_other_account '    if on != Some(by) {' '    if on.is_none() {'
# SGO56 a login refused on stderr hides a limit said before it
k a_limit_on_stderr_shortens_none_and_marks_no_other_account 'trouble_of(line).is_none() && is_rate_limit_line(line)' 'is_rate_limit_line(line)'
# SGO57 a seat rested while it is moved is started again (reason: started_after_its_rest)
k a_seat_rested_while_it_is_moved_stays_stopped '    if moving {' '    if moving && false {'
# SGO58 a codex turn that failed on its limit is not heard (reason: codex_limit_not_heard)
python3 -I scripts/knife.py crates/aibd/src/usage.rs 'has(raw, b"turn/completed")' 'has(raw, b"turn/never")' \
  --expect-fail "usage::tests::a_codex_turn_that_failed_on_its_limit_is_heard" \
  -- cargo test -p aibd --locked --lib "usage::tests::a_codex_turn_that_failed_on_its_limit_is_heard"
# SGO59 a guessed hour counts as used up for long (reason: short_refusal_moves_the_seat)
k a_second_seat_refused_shortly_on_a_full_account_goes_on 'is_some_and(|l| l.until > t + GUESS_S)' 'is_some_and(|l| l.until > t)'
# SGO60 a second seat refused shortly on a full account waits there (reason: second_seat_waits_in_vain)
k a_second_seat_refused_shortly_on_a_full_account_goes_on '        None => is_rate_limit_line(s) && known(' '        None => is_rate_limit_line(s) && false && known('
# SGO61 words that say no time shorten the end that is known (reason: known_end_shortened)
k a_second_seat_refused_shortly_on_a_full_account_goes_on 'let mut until = if guess { until.max(known) } else { until };' 'let mut until = if guess { until } else { until };'
# SGO62 what was said before an empty result is lost (reason: words_before_the_result_lost)
k every_brands_words_of_a_used_up_account_let_its_seats_go_on 'Some(said) if !stops_account(f) => said,' 'Some(said) if stops_account(f) && false => said,'
# SGO63 words of an old turn stay (reason: an_old_turns_words_count)
k every_brands_words_of_a_used_up_account_let_its_seats_go_on $'        .remove(seat_id);\n    let failed = failed.map(' $'        .get(seat_id)\n        .cloned();\n    let failed = failed.map('
# SGO64 a tool's words on stderr move the seat (reason: a_tools_words_move_the_seat)
k a_tools_words_on_stderr_never_move_a_seat 'seat_id.filter(|seat| own || far(seat));' 'seat_id.filter(|seat| own || true || far(seat));'
# SGO65 another brand's words count too (reason: a_tools_words_move_the_seat)
k a_tools_words_on_stderr_never_move_a_seat '*f == family_name && low.contains(w)' '(*f == family_name || true) && low.contains(w)'
# SGO66 a seat goes to a new conversation with no countdown (reason: moved_with_no_warning)
k a_move_to_a_new_conversation_is_counted_down_first 'stuck && counts_down_first(fam, asked)' 'stuck && counts_down_first(fam, asked || true)'
# SGO67 its countdown over, it is counted down again (reason: counted_down_again)
k a_move_to_a_new_conversation_is_counted_down_first '    !asked && !family(provider)' '    !(asked && false) && !family(provider)'
# SGO68 a chain goes back to an account that refused the seat (reason: went_back_to_one_that_refused_it)
k a_move_to_a_new_conversation_is_counted_down_first '.filter(|id| !chain.as_ref().is_some_and(|c| c.tried.contains(id)))' '.filter(|_| true)'
# SGO69 a seat whose move failed is off the list, never told that its account frees
k a_move_to_a_new_conversation_is_counted_down_first '(waited || limit_failed_at(seat).is_some())' '((waited && false) || limit_failed_at(seat).is_some())'
# SGO70 a turn that went well leaves the countdown (reason: moved_after_a_turn_that_went_well)
k every_brands_words_of_a_used_up_account_let_its_seats_go_on 'if failed.is_none() && !keeps_going(' 'if failed.is_some() && !keeps_going('
# SGO71 how long agy says is not read (reason: agys_time_not_read)
k every_brands_words_of_a_used_up_account_let_its_seats_go_on '= crate::agy_wire::resets_in(line) {' '= crate::agy_wire::resets_in("") {'
# SGO72 a codex turn its person stopped counts as one that went well (reason: interrupted_taken_for_well)
python3 -I scripts/knife.py crates/aibd/src/codex_wire.rs $'    if status == Some("interrupted") {\n        return Some(Some(String::new()));' $'    if status == Some("interrupted") {\n        return Some(None);' \
  --expect-fail "codex_wire::tests::a_turns_end_says_how_it_ended" \
  -- cargo test -p aibd --locked --lib "codex_wire::tests::a_turns_end_says_how_it_ended"
# SGO73 a login codex lost is not told (reason: lost_login_not_told)
python3 -I scripts/knife.py crates/aibd/src/codex_wire.rs 'Some("unauthorized") if' 'Some("never") if' \
  --expect-fail "codex_wire::tests::a_turns_end_says_how_it_ended" \
  -- cargo test -p aibd --locked --lib "codex_wire::tests::a_turns_end_says_how_it_ended"
# SGO74 what the turn before said is kept into the next (reason: an_old_turns_words_count)
python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs 'crate::account_relay::turn_begins(seat);' 'let _ = seat;' \
  --expect-fail "account_relay::tests::every_brands_words_of_a_used_up_account_let_its_seats_go_on" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::every_brands_words_of_a_used_up_account_let_its_seats_go_on"
# SGO75 one bare 429 moves the account's idle seats (reason: idle_seat_moved_by_one_429)
k an_idle_seat_waits_out_a_short_limit 'out.retain(|s| carried.contains(s) || !waits_it_out(s));' 'out.retain(|s| carried.contains(s) || !waits_it_out(s) || true);'
# SGO76 a seat refused itself is not moved within the hour (reason: refused_seat_left)
k an_idle_seat_waits_out_a_short_limit 'out.retain(|s| carried.contains(s) || !waits_it_out(s));' 'out.retain(|s| !waits_it_out(s));'
# SGO77 a used-up account with no time is tried every hour (reason: tried_every_hour)
k a_used_up_account_with_no_time_is_not_tried_every_hour 'until = until.max(t + TROUBLE_RETRY_S);' 'until = until.max(t + GUESS_S);'
# SGO78 a bare 429 at the end hides the words before it (reason: words_before_the_result_lost)
k every_brands_words_of_a_used_up_account_let_its_seats_go_on 'Some(said) if is_usage_limit_text(said) && !is_usage_limit_text(f) => said,' 'Some(said) if is_usage_limit_text(said) && false => said,'
# SGO79 a seat refused soon after aibd started is not counted down (reason: refused_seat_waits_for_the_start)
python3 -I scripts/knife.py crates/aibd/src/relay_wait.rs 'return self.since.clone();' 'return BTreeSet::new();' \
  --expect-fail "account_relay::tests::a_move_to_a_new_conversation_is_counted_down_first" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::a_move_to_a_new_conversation_is_counted_down_first"
# SGO80 a tool's words on stderr say that the account is used up (reason: a_tools_words_hold_the_account)
k a_tools_words_on_stderr_never_move_a_seat '    if own_used_up(family_name, line) {' '    if own_used_up(family_name, line) || true {'
# SGO81 a seat refused while the plugin was off is left there (reason: refused_while_off_left)
k an_idle_seat_waits_out_a_short_limit '                (true, listed) => !listed,' '                (true, _) => false,'
# SGO82 a seat waits out a 429 on an account that is full for a day (reason: waits_for_a_day)
k an_idle_seat_waits_out_a_short_limit '                (false, listed) => listed && used_up_for_long(' '                (false, listed) => !listed && used_up_for_long('
# SGO83 an idle seat stays on a disabled account (reason: seat_left_on_a_disabled_account)
k an_idle_seat_waits_out_a_short_limit '                    && !b.disabled.contains_key(&cur)' '                    && true'
# SGO84 its owner signed in again, and the hold stays (reason: held_after_signing_in)
k a_used_up_account_with_no_time_is_not_tried_every_hour 'if taken.is_some_and(|until| b.limits' 'if taken.is_some_and(|until| until == 0 && b.limits'
# SGO85 an end that was named is taken for a guess and dropped (reason: named_end_dropped)
k a_used_up_account_with_no_time_is_not_tried_every_hour 'let named = known > t + GUESS_S && known != last;' 'let named = known > t + GUESS_S && known < last;'
# SGO86 a bare 429 counts as used up before (reason: tried_every_hour by a 429's own end)
k a_used_up_account_with_no_time_is_not_tried_every_hour 'if guess && used_up && !keeps_going(Some(id)) {' 'if guess && (used_up || !named) && !keeps_going(Some(id)) {'
# SGO87 a seat that goes already is counted down again and again (reason: counted_down_over_and_over)
k an_idle_seat_waits_out_a_short_limit '!keeps_conversation(fam) && !goes(seat))' '!keeps_conversation(fam) && (!goes(seat) || true))'
# SGO88 the brand's own words on stderr are lost when a limit stands (reason: own_words_on_stderr_lost)
k a_used_up_account_with_no_time_is_not_tried_every_hour 'Some(l) if !is_usage_limit_text(line) => json!(' 'Some(l) if is_usage_limit_text(line) => json!('
# SGO89 a refused seat whose move failed is never counted down again (reason: never_counted_down_again)
k a_move_to_a_new_conversation_is_counted_down_first '        again.left(seat);' '        again.goes(seat);'
# SGO90 a seat that cannot be moved by itself is counted down again and again (reason: counted_down_for_nothing)
k a_move_to_a_new_conversation_is_counted_down_first '        Ok(dgrs) => !dgrs || dgrs_input,' '        Ok(dgrs) => !dgrs || dgrs_input || true,'
# SGO91 a countdown that was used up serves a later move (reason: an_old_countdown_counts)
k a_move_to_a_new_conversation_is_counted_down_first 'let _counted = book_move_done(seat_id);' 'let _counted = ();'
# SGO92 the line that tells a codex seat to go on is tried once, while it starts (reason: not_told_to_go_on)
python3 -I scripts/knife.py crates/aibd/src/account_relay.rs 'Err(E::Starting | E::Queued | E::Busy) => {}' 'Err(E::Starting | E::Queued | E::Busy) => return false,' \
  --expect-fail "a_codex_seat_goes_on_when_its_account_is_used_up" \
  -- cargo test -p aibd --locked --test codex_goes_on
# SGO93 the line is typed again after it was taken (reason: not_told_to_go_on, told more than once)
python3 -I scripts/knife.py crates/aibd/src/account_relay.rs '                Ok(_) => return true,
                Err(E::Starting' '                Ok(_) => {}
                Err(E::Starting' \
  --expect-fail "a_codex_seat_goes_on_when_its_account_is_used_up" \
  -- cargo test -p aibd --locked --test codex_goes_on
echo "knives-relay-goes-on: 全咬"
