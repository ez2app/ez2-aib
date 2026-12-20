#!/usr/bin/env bash
# aib-knives: os=any
# YR1–YR9 (18992 12-15; 9ad07 after aeb5c 18:18 「workspace API usage limits」 on Key-Ez2SHOP while
# the card said GMAIL): ① the list and the limit card say the account a seat's program started
# with, not the book's; ② the workspace's 「regain access on」 date is kept as the limit;
# ③ a seat whose relay waits for the owner is told to press 「立即切換」, not 「已自動輪替」.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/account_relay.rs
W=apps/web/dist/ws.js
# the test names written out: the knife contract reads only $1..$9
run_() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::the_list_says_the_account_a_seats_program_started_with_not_the_books \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_list_says_the_account_a_seats_program_started_with_not_the_books; }
own_() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_seat_that_waits_for_the_owner_is_told_so_on_its_limit_card \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_that_waits_for_the_owner_is_told_so_on_its_limit_card; }
ws_() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_limit_frees_when_its_words_say \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_limit_frees_when_its_words_say; }
card_() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_limit_card_names_the_running_account_and_who_switches \
  -- cargo test -p aibd --locked --test limit_card_page the_limit_card_names_the_running_account_and_who_switches; }
# YR1 the list says no running account (reason: running_account_not_said)
run_ '        "seat_running": seats_running(live, &run),' '        "seat_running": seats_running(live, &BTreeMap::new()),'
# YR2 a seat counted on the book's account (reason: seat_counted_on_book)
run_ "                            .filter(|x| x.split(':').next() == Some(*name))" "                            .filter(|x| x.split(':').next() == Some(*name) && false)"
# YR3 another family's start counted as this family's (reason: other_family_start_counted)
run_ "                            .filter(|x| x.split(':').next() == Some(*name))" "                            .filter(|x| x.split(':').next() == Some(*name) || true)"
# YR4 a dgrs seat with dgrs input off said to switch on its own (reason: dgrs_off_said_auto)
own_ '        Some(Ok(dgrs)) => dgrs && !dgrs_on,' '        Some(Ok(dgrs)) => dgrs && !dgrs_on && false,'
# YR5 a host / unread / unrecorded seat said to switch on its own (reason: host_said_auto)
own_ '        Some(Err(_)) | None => true,' '        Some(Err(_)) | None => false,'
# YR6 the list does not say the owner's seats (reason: owner_list_not_said)
own_ '    body["seat_relay_owner"] = json!(owner);' '    body["seat_relay_owner"] = json!(owner.len());'
# YR7 the workspace's words not told as a used-up account (reason: workspace_limit_not_told)
ws_ '        || low.contains("regain access on")' '        || low.contains("regain access on") && false'
# YR8 the card reads the book's account first (reason: book_before_running)
card_ '((S.ar.d.seat_running && S.ar.d.seat_running[seatId]) || (S.ar.d.seat_accounts && S.ar.d.seat_accounts[seatId]))' '((S.ar.d.seat_accounts && S.ar.d.seat_accounts[seatId]) || (S.ar.d.seat_running && S.ar.d.seat_running[seatId]))'
# YR9 a seat that waits for the owner told 「已自動輪替」's foot (reason: owner_seat_said_auto)
card_ 'byOwner ? L.ownerFoot : L.relayFoot' 'byOwner ? L.relayFoot : L.relayFoot'
