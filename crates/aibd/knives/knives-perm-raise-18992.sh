#!/usr/bin/env bash
# aib-knives: os=unix   # perm_raise, perm_raise_restart, perm_raise_unstopped, perm_raise_waits, perm_raise_fails, perm_raise_change, perm_raise_unwritten, perm_raise_gap and perm_raise_owed use the seat-input harness (cfg(unix))
# PX1–PX81 (DESIGN-perm-four-18992-1219-r4 §一, Andy 12-19 「暫時提權可以寫」): a seat's permission is raised for a
# time by the owner's signed yes for these very words, when its turn ends; letters wait meanwhile; over, it is back
# at the lower of what it was and what it is, whatever happened in between. Each, broken, turns its test red on its
# own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
kw() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_raise_is_the_owners_waits_for_the_turn_and_goes_back_by_itself \
  -- cargo test -p aibd --locked --test perm_raise a_raise_is_the_owners_waits_for_the_turn_and_goes_back_by_itself; }
kr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_raise_is_low_on_the_disk_and_goes_on_only_when_all_of_it_holds \
  -- cargo test -p aibd --locked --test perm_raise_restart a_raise_is_low_on_the_disk_and_goes_on_only_when_all_of_it_holds; }
ku() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_program_not_seen_to_stop_keeps_the_seat_shut \
  -- cargo test -p aibd --locked --test perm_raise_unstopped a_program_not_seen_to_stop_keeps_the_seat_shut; }
kv() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_raise_that_does_not_come_about_is_never_taken_later \
  -- cargo test -p aibd --locked --test perm_raise_waits a_raise_that_does_not_come_about_is_never_taken_later; }
kf() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_raise_that_goes_wrong_leaves_the_seat_low \
  -- cargo test -p aibd --locked --test perm_raise_fails a_raise_that_goes_wrong_leaves_the_seat_low; }
# PX1 a raise goes on at the second it ends (red on past_its_time)
kl crates/aibd/src/perm_raise.rs '    Some(until) == hold.until(took, t.latest) && until <= latest && now < until' '    Some(until) == hold.until(took, t.latest) && until <= latest && now <= until' perm_raise::tests::a_raise_holds_only_in_what_was_signed
# PX2 the row says when it ends
kl crates/aibd/src/perm_raise.rs '    Some(until) == hold.until(took, t.latest) && until <= latest && now < until' '    (Some(until) == hold.until(took, t.latest) || true) && until <= latest && now < until' perm_raise::tests::a_raise_holds_only_in_what_was_signed
# PX3 past the latest the key signed
kl crates/aibd/src/perm_raise.rs '    Some(until) == hold.until(took, t.latest) && until <= latest && now < until' '    Some(until) == hold.until(took, t.latest) && (until <= latest || true) && now < until' perm_raise::tests::a_raise_holds_only_in_what_was_signed
# PX4 a raise for a time is for good when the row says so
kl crates/aibd/src/perm_raise.rs '        return t.until.is_none() && t.latest.is_none();' '        return t.until.is_none() || t.latest.is_some();' perm_raise::tests::a_raise_holds_only_in_what_was_signed
# PX5 it took effect more than an hour after the press
kl crates/aibd/src/perm_raise.rs '    let waited = t.at <= took && took <= t.at + WAIT_SECS;' '    let waited = t.at <= took && took <= t.at + WAIT_SECS * 9;' perm_raise::tests::a_raise_holds_only_in_what_was_signed
# PX6 it took effect before the press
kl crates/aibd/src/perm_raise.rs '    let waited = t.at <= took && took <= t.at + WAIT_SECS;' '    let waited = took <= t.at + WAIT_SECS;' perm_raise::tests::a_raise_holds_only_in_what_was_signed
# PX7 the clock put back is not seen
kl crates/aibd/src/perm_raise.rs '    let back = t.seen_at.is_some_and(|s| now < s - CLOCK_BACK_SECS) || now < took - CLOCK_BACK_SECS;' '    let back = t.seen_at.is_some_and(|s| now < s - CLOCK_BACK_SECS * 99) || now < took - CLOCK_BACK_SECS;' perm_raise::tests::the_clock_put_back_ends_it
# PX8 one that waited more than an hour still takes effect
kl crates/aibd/src/perm_raise.rs '    at - CLOCK_BACK_SECS <= now && now <= at + WAIT_SECS' '    at - CLOCK_BACK_SECS <= now && now <= at + WAIT_SECS * 9' perm_raise::tests::what_waits_too_long_never_takes_effect
# PX9 「今天」 with nine minutes left
kl crates/aibd/src/perm_raise.rs '    day_end - at >= TODAY_LEAST_SECS' '    day_end - at >= TODAY_LEAST_SECS / 2' perm_raise::tests::what_waits_too_long_never_takes_effect
# PX10 a raise to what it has
kl crates/aibd/src/perm_raise.rs '        Some(want) if want <= have => Err("not_a_raise"),' '        Some(want) if want < have => Err("not_a_raise"),' perm_raise::tests::up_only_and_only_where_the_conversation_stays
# PX11 a brand that begins a new conversation is raised
kl crates/aibd/src/perm_raise.rs '    if LOSES_TALK.contains(&provider) {' '    if LOSES_TALK[..2].contains(&provider) {' perm_raise::tests::up_only_and_only_where_the_conversation_stays
# PX12 coming back takes the higher of two
kl crates/aibd/src/perm_raise.rs '        (Some(x), Some(y)) if x <= y => a.base.as_str(),' '        (Some(x), Some(y)) if x >= y => a.base.as_str(),' perm_raise::tests::coming_back_never_goes_up
# PX13 an item switched off meanwhile comes back
kl crates/aibd/src/perm_raise.rs '    Held::new(base, a.items.both(&b.items).both(&gives))' '    Held::new(base, b.items.both(&gives))' perm_raise::tests::coming_back_never_goes_up
# PX14 a mode aibd does not know is kept
kl crates/aibd/src/perm_raise.rs '        _ => crate::perm_apply::LOWEST,' '        _ => b.base.as_str(),' perm_raise::tests::coming_back_never_goes_up
# PX15 asked again at once after a no
kl crates/aibd/src/perm_raise.rs '            && a.over_why == Some("refused")' '            && a.over_why == Some("refused_knife")' perm_raise::tests::a_no_holds_an_hour_and_three_asks_ten_minutes
# PX16 a fourth ask within ten minutes
kl crates/aibd/src/perm_raise.rs '    if before.iter().filter(|a| now - a.at < ASKS_SECS).count() >= ASKS {' '    if before.iter().filter(|a| now - a.at < ASKS_SECS).count() > ASKS {' perm_raise::tests::a_no_holds_an_hour_and_three_asks_ten_minutes
# PX17 a seat names another seat in its ask
kw crates/aibd/src/perm_raise_act.rs '        .is_some_and(|o| o.keys().all(|k| k == "type" || keys.contains(&k.as_str())))' '        .is_some_and(|o| o.keys().all(|k| k == "type" || keys.contains(&k.as_str()) || k == "seat_id"))'
# PX18 a seat answers its own card
kw crates/aibd/src/seat_input.rs '            if crate::perm_raise_act::is_page_act(&body) {' '            if crate::perm_raise_act::is_page_act(&body) && body["hold"] == "knife" {'
# PX19 a user folder page answers it
kw crates/aibd/src/seat_input.rs '            if !page.confirmed || page.preview || held_as_user_page(&page).await {' '            if !page.confirmed || page.preview || (held_as_user_page(&page).await && page.carried) {'
# PX20 the yes for half an hour is taken for an hour
kl crates/aibd/src/perm_raise_do.rs '        "target": target, "why_sha256": why_sha, "for": hold, "at": at, "latest": latest,' '        "target": target, "why_sha256": why_sha, "for": hold.len() > 99, "at": at, "latest": latest.is_some(),' perm_raise_do::tests::a_row_is_signed_whole
# PX21 it takes effect in the middle of a turn
kw crates/aibd/src/perm_raise_do.rs '    if mid_turn(st, &r.seat_id) {' '    if mid_turn(st, &r.seat_id) && r.state == "on" {'
# PX22 another seat's letter goes in while it is raised
kw crates/aibd/src/perm_raise_do.rs '    e.holds = Some(until);' '    e.holds = Some(until).filter(|_| r.state == "knife");'
# PX23 its own inbox shows the letter
kw crates/aibd/src/seat_send.rs '        && !goes_to_a_raised_seat(r)' '        && (!goes_to_a_raised_seat(r) && by_person(r))'
# PX24 a lowering to the middle ends the raise
kw crates/aibd/src/perm_raise.rs '    new.within(before)' '    new.within(before) || rank(&new.base) < Some(3)'
# PX25 over, it stays where it is
kw crates/aibd/src/perm_raise_do.rs '.map_or_else(lowest, |from| rules::lower_of(held, &from))' '.map_or_else(lowest, |from| if from.base.len() > 99 { from } else { held.clone() })'
# PX26 one kept for good holds letters for good
kw crates/aibd/src/perm_raise_do.rs '        end(st, &o, "kept").await;' '        said(st, &o, "kept", None).await;'
# PX27 closing leaves it high on the disk
kr crates/aibd/src/perm_raise_do.rs '                if !put_low(st, &r.seat_id, &back).await {' '                if back.base.len() > 99 {'
# PX28 one a crash left on goes on
kr crates/aibd/src/perm_raise_do.rs '            ("on", Some(n)) => {' '            ("on", Some(n)) if n.archived => {'
# PX29 over while aibd was closed, it goes on
kr crates/aibd/src/perm_raise_do.rs '    if !same || n.archived || !good(&o, n, now()) {' '    if !same || n.archived || (!good(&o, n, now()) && n.archived) {'
# PX30 aibd back, the letters go in while it is still raised
kr crates/aibd/src/perm_raise_do.rs '        hold_letters(r, r.until);' '        hold_letters(r, r.until);mem().entry(r.seat_id.clone()).or_default().holds = None;'
# PX31 the row names another seat
kl crates/aibd/src/perm_raise_do.rs '        "seat": seat, "provider": provider, "persona": persona,' '        "seat": seat.len() > 99, "provider": provider, "persona": persona,' perm_raise_do::tests::a_row_is_signed_whole
# PX32 another brand or persona is the one signed
kl crates/aibd/src/perm_raise_do.rs '        "seat": seat, "provider": provider, "persona": persona,' '        "seat": seat, "provider": provider.len() > 99, "persona": persona.len() > 99,' perm_raise_do::tests::a_row_is_signed_whole
# PX33 from where is not signed
kl crates/aibd/src/perm_raise_do.rs '        "from": from.base, "from_items": from.items.json(),' '        "from": from.base.len() > 99, "from_items": from.items.json(),' perm_raise_do::tests::a_row_is_signed_whole
# PX34 letters judged by the raised mode
kl crates/aibd/src/perm_raise_do.rs '        Some(m) => m.low.as_ref().map(|(l, _)| l.clone()),' '        Some(m) => m.low.as_ref().map(|(l, _)| l.clone()).and(mode),' perm_raise_do::tests::letters_wait_from_the_press_on
# PX35 what was written before the press is kept back too
kl crates/aibd/src/perm_raise_do.rs '        .is_some_and(|m| m.low.as_ref().is_none_or(|(_, since)| created >= *since))' '        .is_some_and(|m| m.low.as_ref().is_none_or(|(_, since)| created >= *since - 9999))' perm_raise_do::tests::letters_wait_from_the_press_on
# PX36 a note that came since is lost
kl crates/aibd/src/perm_raise_do.rs '    if n.get(seat).is_some_and(|w| w == words) {' '    if n.get(seat).is_some_and(|w| w == words || !words.is_empty()) {' perm_raise_do::tests::a_seat_reads_what_it_is_back_to_once
# PX37 a person's words go into the higher program not seen to stop
ku crates/aibd/src/sessions.rs '            return Err(InputError::Shut);' '            tracing::warn!(why = InputError::Shut.code(), "knife");'
# PX38 aibd keeps it only in the row
ku crates/aibd/src/perm_raise_do.rs '    mem().get(seat).is_some_and(|m| m.shut)' '    mem().get(seat).is_some_and(|m| m.shut && m.holds.is_none())'
# PX39 aibd back, a seat left unstopped is open
ku crates/aibd/src/perm_raise_do.rs '            ("unstopped", _) => {' '            ("unstopped", None) => {'
# PX40 a program left in its folder is not looked for
ku crates/aibd/src/perm_raise_do.rs '            .any(|l| l.seat_id == seat)' '            .any(|l| l.seat_id == seat && l.pid == 0)'
# PX41 the card does not say which program is left
ku crates/aibd/src/perm_raise_do.rs '            if r.state == "unstopped" {' '            if r.state == "unstopped" && r.why.len() > 9999 {'
# PX42 aibd back, it is where it was signed and not where it was lowered to
kv crates/aibd/src/perm_raise_do.rs 'rules::lower_of(&held, &to), "raise_timed")' 'rules::lower_of(&to, &to), "raise_timed")'
# PX43 a seat the person stopped is started by its raise's end
kv crates/aibd/src/perm_raise_do.rs '    let ran = runs(st, &r.seat_id);' '    let ran = runs(st, &r.seat_id) || !n.archived;'
# PX44 a turn goes on for good past its time
kl crates/aibd/src/perm_raise.rs '    in_turn && now - since < OVER_TURN_SECS' '    in_turn && now - since < OVER_TURN_SECS * 99' perm_raise::tests::a_turn_may_finish_for_ten_minutes
# PX45 its time over, it is cut off in its turn
kf crates/aibd/src/perm_raise.rs '    in_turn && now - since < OVER_TURN_SECS' '    in_turn && now - since < OVER_TURN_SECS && now == 0'
# PX46 its start failed, the higher one stays written
kf crates/aibd/src/perm_raise_do.rs '        if !put_low(st, &r.seat_id, &from).await {' '        if from.base.len() > 99 {'
# PX47 a seat that did not start again is not said
kf crates/aibd/src/perm_raise_do.rs '    moved(st, "over", &o).await;' '    moved(st, "waiting", &o).await;'
# PX48 over while another start has it, it is not shut
kf crates/aibd/src/perm_raise_do.rs '        // another start has it: shut until that start comes through at_start at the lower one' '        if n.archived || !n.archived { return true; }'
# PX49 read while raised: the conversation is told at its next turn
kf crates/aibd/src/sessions.rs '        let caught = (starts && crate::perm_raise_do::holds(seat_id).is_none())' '        let caught = (starts && crate::perm_raise_do::holds(seat_id).is_none_or(|_| true))'
# PX50 stopped in the middle of a turn, it still counts as in it
kv crates/aibd/src/perm_raise_do.rs '    st.sessions.in_turn(seat) && runs(st, seat)' '    st.sessions.in_turn(seat) && (runs(st, seat) || !seat.is_empty())'
kg() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_raise_changed_while_it_is_on_ends_as_the_person_left_it \
  -- cargo test -p aibd --locked --test perm_raise_change a_raise_changed_while_it_is_on_ends_as_the_person_left_it; }
# PX51 one item switched off ends the raise: the rest of it stays for good
kg crates/aibd/src/perm_raise.rs '    new.within(before)' '    new.within(before) || before.within(new)'
# PX52 signed for good while it is on, its row does not say so: no way back
kg crates/aibd/src/perm_raise_do.rs '    k.over_why = Some("kept".into());' '    k.over_why = Some("kept_after".into());'
kb() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_seat_that_cannot_be_written_low_stays_shut_and_counted \
  -- cargo test -p aibd --locked --test perm_raise_unwritten a_seat_that_cannot_be_written_low_stays_shut_and_counted; }
# PX53 not written low as aibd closes, its row says it is low (001c4: an older aibd opens on it)
kb crates/aibd/src/perm_raise_do.rs '                if !put_low(st, &r.seat_id, &back).await {' '                if !put_low(st, &r.seat_id, &back).await && back.base.is_empty() {'
# PX54 its time over and not written low, it is let go and started again as it was
kb crates/aibd/src/perm_raise_do.rs '    if !put_low(st, &r.seat_id, &back).await || !stopped {' '    if (!put_low(st, &r.seat_id, &back).await && back.base.is_empty()) || !stopped {'
# PX55 its program gone, it is let go though not written low
kb crates/aibd/src/perm_raise_do.rs '    if put_low(st, &r.seat_id, &low).await {' '    if put_low(st, &r.seat_id, &low).await || !low.base.is_empty() {'
# PX56 aibd starts on one that was not written low and cannot write it either: let go
kb crates/aibd/src/perm_raise_do.rs '                if put_low(st, &r.seat_id, &back).await {' '                if put_low(st, &r.seat_id, &back).await || !back.base.is_empty() {'
kp() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_raise_never_outlives_its_row \
  -- cargo test -p aibd --locked --test perm_raise_gap a_raise_never_outlives_its_row; }
# PX57 its row ended between the row and the writing: it stays high, and nothing ends it (aeb5c M1 b)
kp crates/aibd/src/perm_raise_do.rs '    let stands = |x: &PermRaise| x.raise_id == o.raise_id && x.state == "on";' '    let stands = |x: &PermRaise| x.raise_id == o.raise_id && x.state == "on" || !o.raise_id.is_empty();'
# PX58 the same, the row not found counted as still there
kp crates/aibd/src/perm_raise_do.rs '    if !matches!(open_row(st, &r.seat_id).await, Ok(Some(x)) if stands(&x)) {' '    if matches!(open_row(st, &r.seat_id).await, Ok(Some(x)) if !stands(&x)) {'
# PX59 a look while a start has the seat ends its row (aeb5c M1 a)
kp crates/aibd/src/perm_raise_do.rs '            let Some(_held) = crate::revive::hold(&r.seat_id) else {' '            let Some(_held) = crate::revive::hold(&format!("{}-knife", r.seat_id)) else {'
# PX60 a row with no signature goes on
kp crates/aibd/src/perm_raise_do.rs '        && signed(r, &n.provider, &n.persona, crate::owner_ok::verify)' '        && (signed(r, &n.provider, &n.persona, crate::owner_ok::verify) || r.sig.is_none())'
# PX61 the seat's permission changed while it waited: raised all the same (PR5)
kp crates/aibd/src/perm_raise_do.rs '    } else if from.as_ref() != Some(&n.held) {' '    } else if from.as_ref() != Some(&n.held) && n.held.base.is_empty() {'
# PX62 the seat's persona changed while it waited: raised all the same (PR5)
kp crates/aibd/src/perm_raise_do.rs '    } else if !signed(&r, &n.provider, &n.persona, crate::owner_ok::verify) {' '    } else if !signed(&r, &n.provider, &n.persona, crate::owner_ok::verify) && r.sig.is_none() {'
# PX63 given with no window that signs (PR20)
kp crates/aibd/src/perm_raise_act.rs '        return Err(Box::new(no("owner_window_none")));' '        tracing::warn!("knife");'
# PX64 a raise that does not go on leaves the seat as another aibd left it
kp crates/aibd/src/perm_raise_do.rs '    if n.held.within(&back) || put_low(st, &r.seat_id, &back).await {' '    if n.held.within(&back) || !why.is_empty() || put_low(st, &r.seat_id, &back).await {'
# PX65 the raises not read as aibd started: a seat starts at what a crash left (PR31)
kp crates/aibd/src/perm_raise_do.rs '        BOOT_OWED.store(true, std::sync::atomic::Ordering::SeqCst);' '        BOOT_OWED.store(false, std::sync::atomic::Ordering::SeqCst);'
# PX66 the wall clock put back lengthens it (PR29)
kl crates/aibd/src/perm_raise_do.rs '    ends.is_some_and(|e| std::time::Instant::now() >= e)' '    ends.is_some_and(|e| std::time::Instant::now() >= e && seat.is_empty())' perm_raise_do::tests::a_raise_runs_out_by_the_running_clock_too
# PX67 a raised seat's stop and start keep every other seat waiting
kl crates/aibd/src/perm_raise_do.rs '        .is_some_and(|m| m.holds.is_some() || m.wants.is_some())' '        .is_some_and(|m| m.holds.is_some() && m.wants.is_some())' perm_raise_do::tests::only_a_raised_seat_has_its_turns_end_apart
# PX68 no local clock: another place's day is signed as today (aeb5c M2)
kl crates/aibd/src/perm_raise_act.rs '        (Hold::Today, None) => Err("today_unknown"),' '        (Hold::Today, None) => Ok(at - at % 86_400 + 86_340),' perm_raise_act::tests::today_is_given_only_where_its_end_is_known_and_not_near
# PX69 a day an hour longer ends an hour early
kl crates/aibd/src/touch.rs '        s if s >= 12 * 3600 => first + (LAST_MINUTE - s),' '        s if s >= 12 * 3600 => first + (LAST_MINUTE - s) / 9999,' touch::tests::a_day_ends_at_its_own_last_minute
# PX70 a day an hour shorter ends in the next one
kl crates/aibd/src/touch.rs '        s => first.saturating_sub(s + 60),' '        s => first.saturating_sub(s / 9999),' touch::tests::a_day_ends_at_its_own_last_minute
# PX71 a seat whose higher program may still run has its work given to another (PR38)
kl crates/aibd/src/dev_flow_queue.rs '    if crate::perm_raise_do::shut(seat) {' '    if crate::perm_raise_do::shut(seat) && task.is_empty() {' dev_flow_queue::tests::a_shut_seat_keeps_its_work
ko() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail taken_back_in_a_turn_is_taken_back_though_aibd_ends_first \
  -- cargo test -p aibd --locked --test perm_raise_owed taken_back_in_a_turn_is_taken_back_though_aibd_ends_first; }
# PX72 taken back at the turn's end, in memory only (afb95 M2)
ko crates/aibd/src/perm_raise_do.rs '    if !matches!(off(move || db.lower_put(&row)).await, Some(Ok(()))) {' '    if row.seat_id.is_empty() && !matches!(off(move || db.lower_put(&row)).await, Some(Ok(()))) {'
# PX73 aibd closes on one kept for good that was to go down: left high for an older aibd
ko crates/aibd/src/perm_raise_do.rs '        if put_low(st, &seat, &rules::lower_of(&n.held, &to)).await {' '        if to.base.is_empty() && put_low(st, &seat, &rules::lower_of(&n.held, &to)).await {'
# PX74 killed first: the next aibd does not take it back
ko crates/aibd/src/perm_raise_do.rs '        if shut || down_at_start(st, &l.seat_id, row, &w).await.is_err() {' '        if shut || w.at >= 0 || down_at_start(st, &l.seat_id, row, &w).await.is_err() {'
# PX75 it went down and is still on the list
ko crates/aibd/src/perm_raise_do.rs '    if !matches!(off(move || db.lower_done(&id)).await, Some(Ok(()))) {' '    if !id.is_empty() || !matches!(off(move || db.lower_done(&id)).await, Some(Ok(()))) {'
# PX76 a page carried over the update is only refused (afb95 L2)
ko crates/aibd/src/seat_input.rs '                    "perm_raise",' '                    "seat_open",'
# PX77 no latest time is said (afb95 L1)
ko crates/aibd/src/perm_raise_do.rs '        Ok(("at_turn_end", back_by(seat)))' '        Ok(("at_turn_end", back_by(seat).filter(|t| *t < 0)))'
# PX78 the end of a raise forgets what the seat was to go down to (afb95 L3)
kl crates/aibd/src/perm_raise_do.rs '        m.entry(seat.to_owned()).or_default().wants = Some(wants);' '        m.entry(seat.to_owned()).or_default().wants = Some(wants).filter(|w| w.at < 0);' perm_raise_do::tests::what_a_seat_is_to_go_down_to_outlives_its_raise
# PX79 it goes back to where the raise began, though it was to go lower
kl crates/aibd/src/perm_raise_do.rs '        Some(w) => rules::lower_of(&back, &w.to),' '        Some(w) if w.at < 0 => rules::lower_of(&back, &w.to), Some(_) => back,' perm_raise_do::tests::what_a_seat_is_to_go_down_to_outlives_its_raise
# PX80 product code makes a stop fail (afb95 N1)
kl crates/aibd/src/perm_raise_do.rs '    crate::seat_token::tokens().revoke(&r.seat_id);' '    crate::seat_token::tokens().revoke(&r.seat_id); crate::sessions::stops_leave_it_running_for_test(false);' perm_raise_do::tests::no_product_code_makes_a_stop_fail
# PX81 a second press writes a second row, not over the first
python3 -I scripts/knife.py crates/aib-store/src/perm_raise.rs '                "INSERT OR REPLACE INTO perm_lower (seat_id, base, items, why, at)' '                "INSERT OR IGNORE INTO perm_lower (seat_id, base, items, why, at)' --expect-fail a_seat_to_go_down_is_kept_until_it_went \
  -- cargo test -p aib-store --locked --lib a_seat_to_go_down_is_kept_until_it_went
# PX82 Windows' clock says 9 past as 9, not 09: not taken as a minute, the window falls back to UTC
kl crates/aibd/src/touch.rs '        out.push_str(&format!("{n:02}"));' '        out.push_str(&format!("{n}"));' a_format_is_filled_in_as_date_would
# PX83 a unix second taken as one of 1601's
python3 -I scripts/knife.py crates/aib-sys/src/localclock.rs '    let t = at.checked_add(11_644_473_600)?.checked_mul(10_000_000)?;' '    let t = at.checked_add(0)?.checked_mul(10_000_000)?;' --expect-fail localclock::tests::a_unix_second_is_counted_from_1601 \
  -- cargo test -p aib-sys --locked --lib localclock::tests::
kz() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail what_a_raised_seat_left_in_its_folder_is_not_started_at_its_old_level \
  -- cargo test -p aibd --locked --test perm_raise_folder what_a_raised_seat_left_in_its_folder_is_not_started_at_its_old_level; }
# PX84 a settings file it left is loaded when it starts at its old level (afb95 L1)
kz crates/aibd/src/revive.rs '        dir.is_dir() && crate::seats::project_settings_in(&dir, home.as_deref()).is_none()' '        dir.is_dir() || crate::seats::project_settings_in(&dir, home.as_deref()).is_none()'
# PX85 it stays stopped and nobody is told by what
kz crates/aibd/src/perm_raise_do.rs '            v["folder_has"] = json!(folder_has(st, seat).await);' '            v["folder_has"] = json!(folder_has(st, seat).await.filter(String::is_empty));'
# PX86 the raises not read, a restart is judged by what a crash left: a fingerprint for a start that will be low
kp crates/aibd/src/seat_input.rs '    if !crate::perm_raise_do::read_in(&st).await {' '    if seat_id.is_empty() {'
