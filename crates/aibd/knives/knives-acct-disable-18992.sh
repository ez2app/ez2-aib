#!/usr/bin/env bash
# aib-knives: os=any
# AD1–AD35 (18992 12-15; Andy 18:0x 緊急停用, DESIGN-acct-disable-18992-1215 §2 §4 §5): a
# disabled account is never picked, relayed to or chosen; a seat on it does not start (the
# first account too, a parent's in a preview); its key is not handed out; the list says when;
# disabling and using again come from the built-in page in this pairing only, using again after
# the owner's fingerprint. AD15–AD24 (afb95 REVIEW-acct-disable-r1-3q): the seats on it are
# stopped by default with their work under way (a receipt under way withdrawn, a test machine
# said); on on the next account only when ticked and only after the stop; the window's lines.
# AD25–AD32 (afb95 REVIEW-acct-disable-42e4ee1177 M1, 1493ca73d9 (1) (2)): a relay holding the
# seat gives it up; a lease is never carried on; a book that does not read gives no key, starts
# no seat and is not written over; the helper reads the book of the home aibd named.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
I=crates/aibd/src/seat_input.rs
# the test names written out: the knife contract reads only $1..$9
pick() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_disabled_account_is_never_picked_relayed_to_or_used \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_disabled_account_is_never_picked_relayed_to_or_used; }
start() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_seat_on_a_disabled_account_does_not_start \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_on_a_disabled_account_does_not_start; }
dis() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail account_relay::tests::a_disable_stops_its_seats_and_goes_on_only_when_ticked \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_disable_stops_its_seats_and_goes_on_only_when_ticked; }
rr() { python3 -I scripts/knife.py crates/aibd/src/receipt_run.rs "$1" "$2" \
  --expect-fail receipt_run::tests::a_seat_stopped_for_its_disabled_account_has_its_runs_under_way_withdrawn \
  -- cargo test -p aibd --locked --lib receipt_run::tests::a_seat_stopped_for_its_disabled_account_has_its_runs_under_way_withdrawn; }
race() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_relay_holding_a_seat_whose_account_was_disabled_gives_it_up \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_relay_holding_a_seat_whose_account_was_disabled_gives_it_up; }
book() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_book_that_does_not_read_gives_no_key_and_is_not_written_over \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_book_that_does_not_read_gives_no_key_and_is_not_written_over; }
kb() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail a_disabled_or_unread_book_gives_no_key_whatever_home_the_seat_names \
  -- cargo test -p aibd --locked --test acct_key_book a_disabled_or_unread_book_gives_no_key_whatever_home_the_seat_names; }
page() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail seat_input::tests::an_account_is_disabled_and_used_again_from_the_built_in_page_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::an_account_is_disabled_and_used_again_from_the_built_in_page_only; }
# AD1 a disabled account picked and relayed to (reason: disabled_picked)
pick $'        if self.disabled.contains_key(id) {\n            return true;' $'        if self.disabled.contains_key(id) && id.is_empty() {\n            return true;'
# AD2 all disabled said when one is (reason: all_disabled_not_said)
pick '            .all(|id| self.disabled.contains_key(id))' '            .any(|id| self.disabled.contains_key(id))'
# AD3 a seat on a disabled account started (reason: disabled_started)
start '    if off(book) || parent.is_some_and(off) {' '    if off(book) && parent.is_some_and(off) {'
# AD4 the parent's book not read in a preview (reason: parents_disabled_not_read)
start '    if off(book) || parent.is_some_and(off) {' '    if off(book) || parent.is_some_and(off) && false {'
# AD5 a seat on the first account not checked (reason: first_disabled_started)
start $'        .unwrap_or_else(|| first_id(family_name));\n    let off' $'        .unwrap_or_else(|| first_id(family_name) + "-x");\n    let off'
# AD6 a disabled key handed out (reason: disabled_key_given)
start $'    !book.disabled.contains_key(id)\n}' $'    !book.disabled.contains_key(id) || true\n}'
# AD7 the preview's snapshot drops what its parent disabled (reason: snapshot_drops_disabled)
start $'            .filter(|(id, _)| kept(id))\n            .map(|(k, v)| (k.clone(), v.clone()))\n            .collect(),\n        accounts,' $'            .filter(|(id, _)| kept(id))\n            .filter(|_| false)\n            .map(|(k, v)| (k.clone(), v.clone()))\n            .collect(),\n        accounts,'
# AD8 the list does not say when (reason: disabled_at_not_listed)
start '"disabled_at": book.disabled.get(id.as_str()).map(|d| d.at),' '"disabled_at": book.disabled.get(id.as_str()).map(|d| d.at).filter(|_| false),'
# AD9 the key helper hands a disabled key out (reason: key_or_choice_not_refused)
start '    if let Some(why) = key_refusal(book_home.as_deref(), id) {' '    if let Some(why) = key_refusal(book_home.as_deref(), id).filter(|_| false) {'
# AD10 a disabled account chosen for the next seats (reason: key_or_choice_not_refused)
start $'    if book.disabled.contains_key(&id) {\n        return refuse(StatusCode::CONFLICT, DISABLED);' $'    if book.disabled.contains_key(&id) && id.is_empty() {\n        return refuse(StatusCode::CONFLICT, DISABLED);'
# AD11 a user page or a carried pairing disables (reason: a_user_page_or_a_carried_pairing_disables)
page crates/aibd/src/seat_input.rs '            if disable_not_from_this_page {' '            if disable_not_from_this_page && false {'
# AD12 a user page or a carried pairing uses an account again (reason: a_user_page_or_a_carried_pairing_disables)
page crates/aibd/src/seat_input.rs '            if enable_not_from_this_page {' '            if enable_not_from_this_page && false {'
# AD13 used again without the owner's fingerprint (reason: enabled_without_the_fingerprint)
page crates/aibd/src/account_relay.rs $'    if !crate::owner_ok::approved_for(&ticket, &ask) {\n        return crate::repos::not_approved();\n    }\n    let done = with_book(&home, |b| b.disabled.remove(&id).is_some());' $'    if !crate::owner_ok::approved_for(&ticket, &ask) && false {\n        return crate::repos::not_approved();\n    }\n    let done = with_book(&home, |b| b.disabled.remove(&id).is_some());'
# AD14 a preview disables its parent's account (reason: a_preview_disables_its_parents)
page crates/aibd/src/account_relay.rs $'    if accounts_are_parents() {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some(ask) = asked_disable(&body) else {' $'    if accounts_are_parents() && false {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some(ask) = asked_disable(&body) else {'
# AD15 沒勾接續卻接上了: unticked goes on (reason: rejoined_unticked)
dis crates/aibd/src/account_relay.rs '    asked && stopped && !lease_held && REJOIN_ON_DISABLE.contains(&family_name)' '    (asked || stopped) && stopped && !lease_held && REJOIN_ON_DISABLE.contains(&family_name)'
# AD16 沒勾接續卻接上了: ticked by default (reason: rejoined_unticked)
dis crates/aibd/src/account_relay.rs '        rejoin: flag("rejoin", false)?,' '        rejoin: flag("rejoin", true)?,'
# AD17 the seats not stopped by default (reason: stop_seats_not_default)
dis crates/aibd/src/account_relay.rs '        stop_seats: flag("stop_seats", true)?,' '        stop_seats: flag("stop_seats", false)?,'
# AD18 the confirm window without the leak line (reason: leak_line_missing)
dis crates/aibd/src/account_relay.rs '    let mut lines = vec![LEAK_LINE.to_owned()];' '    let mut lines = vec![LEAK_LINE.to_owned()].split_off(1);'
# AD19 a seat with work under way not stopped on a disable (reason: busy_seat_not_stopped)
dis crates/aibd/src/account_relay.rs '    let stop = stop_seat(st, seat_id, true).await;' '    let stop = stop_seat(st, seat_id, rejoin && false).await;'
# AD20 a relay stops a seat with work under way (reason: relay_stops_busy)
dis crates/aibd/src/account_relay.rs '    if let Some(why) = busy.filter(|_| !emergency) {' '    if let Some(why) = busy.filter(|_| !emergency && false) {'
# AD21 told to go on before the next account took it (reason: line_before_next)
dis crates/aibd/src/account_relay.rs $'        relay_pick(home, seat_id, family_name, how, t).ok_or("no_next_account")?;' $'        relay_pick(home, seat_id, family_name, how, t).ok_or("no_next_account").unwrap_or_default();'
# AD22 a stopped seat left waiting is relayed on its own (reason: stopped_seat_left_waiting)
dis crates/aibd/src/account_relay.rs $'            for s in &on {\n                b.waiting.remove(s);' $'            for s in &on {\n                b.waiting.remove(&format!("{s}-x"));'
# AD23 a receipt under way left to go green (reason: run_under_way_not_withdrawn)
rr '        .filter(|r| in_flight(r) && r.seat_id == seat_id)' '        .filter(|r| !in_flight(r) && r.seat_id == seat_id)'
# AD24 the window without the measured words when the seats go on (reason: no_stop_not_said)
dis crates/aibd/src/account_relay.rs '    if !stop_seats {' '    if !stop_seats && n == usize::MAX {'
# AD25 沒勾接續卻接上了: the relay holding the seat starts it on the next account (reason: rejoined_unticked)
race "$(printf '    let conv = crate::seats::new_uuid().map_err(|_| "no_id")?;\n    // its account disabled while this relay held it: not started on the next one\n    if stopped_for_disable(seat_id) {')" "$(printf '    let conv = crate::seats::new_uuid().map_err(|_| "no_id")?;\n    // its account disabled while this relay held it: not started on the next one\n    if stopped_for_disable(seat_id) && conv.is_empty() {')"
# AD26 沒勾接續卻接上了: the mark set after the stop (reason: rejoined_unticked)
race '    mark_disable_stop(seat_id);' '    mark_disable_stop(&format!("{seat_id}-x"));'
# AD27 沒勾接續卻接上了: the mark not read (reason: rejoined_unticked)
race '        .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(RELAY_EVERY_S))' '        .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(RELAY_EVERY_S * 0))'
# AD28 the seat that goes on keeps the lease (reason: rejoined_with_the_lease)
dis crates/aibd/src/account_relay.rs '    asked && stopped && !lease_held && REJOIN_ON_DISABLE.contains(&family_name)' '    asked && stopped && (!lease_held || asked) && REJOIN_ON_DISABLE.contains(&family_name)'
# AD29 a book that does not read written over with an empty one (reason: unread_book_written_over)
book '    let mut b = load_book(home).map_err(std::io::Error::other)?;' '    let mut b = load_book(home).unwrap_or_default();'
# AD30 a book that does not read starts a seat (reason: unread_book_starts)
book '    gate_of(&load_book(&home)?, parent.as_ref(), seat_id, family_name)' '    gate_of(&load_book(&home).unwrap_or_default(), parent.as_ref(), seat_id, family_name)'
# AD31 a book that does not read gives the key (reason: unread_book_gives_key)
book '        None | Some(Err(_)) => Some(BOOK_UNREAD),' '        None | Some(Err(_)) => None,'
# AD32 the seat's HOME chooses the book (reason: seat_home_chose_the_book)
kb '        Some(h) => Some(h.to_path_buf()),' '        Some(h) => crate::plugins_page::home_now().or(Some(h.to_path_buf())),'
# AD33 (afb95 ec66855e07 M2) a home whose book lists no such key account hands the key out (reason: unknown_account_gives_key)
book '        Some(Ok(b)) if !key_account(&b, id) => Some(ACCOUNT_UNKNOWN),' '        Some(Ok(b)) if !key_account(&b, id) && id.is_empty() => Some(ACCOUNT_UNKNOWN),'
# AD34 (N3) a lease that cannot be told counted as none: 接續 carries it (reason: unread_hosts_said_free)
book '    let lease_held = busy == Some("lease_held_or_queued") || lease != Some(false);' '    let lease_held = busy == Some("lease_held_or_queued") || lease == Some(true);'
# AD35 (N3) a hosts file that does not read said to hold none (reason: unread_hosts_said_free)
book '        return (!file_there).then_some(false);' '        return (!file_there || true).then_some(false);'
