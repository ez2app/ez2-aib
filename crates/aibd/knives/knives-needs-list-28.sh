#!/usr/bin/env bash
# aib-knives: os=unix
# NEL (待決收齊, aibd::needs): one list of what waits for the person; what cannot be read is said, never none; only the
# owner's page reads it and is told when it changed; an owner's window is listed with no way to say yes.
# Every mutant keeps the changed names in use, so it builds under -D warnings and only an assertion can catch it.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
n() { python3 -I scripts/knife.py crates/aibd/src/needs.rs "$1" "$2" --expect-fail "needs::tests::$3" -- cargo test -p aibd --locked --lib "needs::tests::$3"; }
r() { python3 -I scripts/knife.py crates/aibd/src/needs/read.rs "$1" "$2" --expect-fail "needs::read::tests::$3" -- cargo test -p aibd --locked --lib "needs::read::tests::$3"; }
live() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail the_owners_page_reads_what_waits_and_is_told_when_it_changed -- cargo test -p aibd --locked --test needs the_owners_page_reads_what_waits_and_is_told_when_it_changed; }
# NEL0 the control: a word in a comment changes nothing
cargo run -q --locked -p aib-xtask -- knife-control --name NEL0 \
  --mark crates/aibd/src/needs.rs '/// One thing that waits for the person.' \
  --run 'test needs::=20' \
  -- cargo test -p aibd --locked --lib needs::
# NEL1 a kind nobody read is left out in silence
n '            None => unread.push(kind),' '            None => not_here.push((kind, "none")),' what_is_not_read_is_said_and_never_none
# NEL2 a kind partly read is not said unread
n '                unread.push(kind);' '                unread.extend(Some(kind).filter(|_| part.is_empty()));' what_is_not_read_is_said_and_never_none
# NEL3 what the person put off stays on the list
n '    needs.retain(|n| !taken.contains(&n.id) && n.deadline.is_none_or(|d| d > now));' '    needs.retain(|n| !(taken.contains(&n.id) && now < 0) && n.deadline.is_none_or(|d| d > now));' what_ran_out_or_was_put_off_goes
# NEL4 a seat on a refused account is a broken one too
n '    needs.retain(|n| n.kind != BROKEN || !n.seats.iter().any(|s| by_account.contains(s)));' '    needs.retain(|n| n.kind != BROKEN || by_account.len() < 99);' a_refused_account_is_one_row_and_not_a_broken_seat_too
# NEL5 a flow file that cannot be read is no council
r '        Err(_) => return Got::Unread(Vec::new()),' '        Err(_) => return Got::Some(Vec::new()),' a_council_that_cannot_be_read_is_said
# NEL6 a merge that went through, said by the seat's code alone, does not take the stopped one off
r '    whole.or_else(|| text("seat").map(str::to_owned))' '    whole.or_else(|| text("seat").map(|s| format!("{s}?")))' a_stopped_merge_waits_until_the_seat_merged
# NEL7 a seat whose account is still full is asked about
r '            (Some(a), Some(b)) => b.limits.get(a).map(|l| at(l.until)),' '            (Some(a), Some(b)) => b.limits.get(a).map(|l| at(l.until).min(0)),' a_full_account_waits_for_the_person_only_once_it_frees
# NEL15 a seat the relay takes on is asked about
r '                _ if relay == Some(true) => {}' '                _ if relay == Some(true) && now < 0 => {}' a_full_account_waits_for_the_person_only_once_it_frees
# NEL8 a login refused once is listed
r '        if x.kind == REFUSED_LOGIN && x.times < 2 {' '        if x.kind == REFUSED_LOGIN && x.times < 1 {' a_refused_account_is_one_row_with_its_seats
# NEL9 the account book not read is no refused login
r '        login: known(login.into_values().collect(), book.is_some()),' '        login: known(login.into_values().collect(), book.is_some() || relay.is_some()),' the_account_book_not_read_is_said
# NEL16 a seat that runs is listed by an end the store kept
r '        if seat.state == aib_store::ARCHIVED || seen.contains(&seat.seat_id) {' '        if seat.state == aib_store::ARCHIVED || (seen.contains(&seat.seat_id) && now < 0) {' a_seat_that_stopped_before_aibd_started_is_not_lost
# NEL17 a seat that stopped long ago stands in the list for good
r 'e.at.is_none_or(|t| now - t < OLD_END_SECS);' 'e.at.is_none_or(|t| now - t < OLD_END_SECS * 99);' a_seat_that_stopped_before_aibd_started_is_not_lost
# NEL19 a seat's last words refuse its account (the review of 12-23)
r '                _ => broken.push(error(session, "", *when, why)),' '                (Some("登入"), Some(a)) => drop(login.insert(a.clone(), login_need(a, session, REFUSED_LOGIN))), _ => broken.push(error(session, "", *when, why)),' a_seats_last_words_do_not_refuse_its_account
# NEL20 what a seat said days ago is read as its account's state now
r '                said: None,' '                said: Some("額度"),' a_seat_that_stopped_before_aibd_started_is_not_lost
# NEL10 a waiting window is listed with its ticket
python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs \
  '                key: params_sha256(ticket.as_bytes())[..16].to_owned(),' \
  '                key: ticket.clone(),' \
  --expect-fail owner_ok::tests::a_waiting_window_is_listed_without_its_ticket \
  -- cargo test -p aibd --locked --lib owner_ok::tests::a_waiting_window_is_listed_without_its_ticket
# NEL11 a page that is not the owner's reads it
live crates/aibd/src/needs.rs '    if !crate::consent_pending::owner_page(page, user_page) {' '    if !crate::consent_pending::owner_page(page, user_page) && page.digest.is_empty() {'
# NEL12 a stream that takes every type is told
live crates/aibd/src/events_push.rs '        self.0.is_some() && self.wants(t)' '        self.0.as_ref().is_none_or(|v| !v.is_empty()) && self.wants(t)'
# NEL13 told though the list is the same one
live crates/aibd/src/needs/push.rs '        if rev != last {' '        if rev != last || !rev.is_empty() {'
# NEL14 a page that is not the owner's is told (asked as its stream opens and again before each notice: either alone holds,
# so what both ask is dropped; a revoked page's stream ends by itself: knives-stream-revoke-wake)
live crates/aibd/src/needs/push.rs '    crate::consent_pending::still_pushed_to(c, pairing).await' '    crate::consent_pending::still_pushed_to(c, pairing).await || pairing.is_some()'
# NEL18 the list as the looking starts is not told
live crates/aibd/src/needs/push.rs '    let _ = tx().send(notice(&first, &last));' '    let _ = tx().len() + notice(&first, &last).to_string().len();'
