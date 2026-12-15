#!/usr/bin/env bash
# aib-knives: os=unix   # the carry test is cfg(unix) (it makes a link); the book test runs anywhere
# KV1–KV10 (18992 12-15; 9ad07 (b); KV10 afb95 12-16 never through a link): a seat started again with its conversation keeps its account
# until that one is at its limit, disabled, not usable or gone; a new or cleared seat follows the
# order; the conversation carried is the newest one, an older copy in the folder it goes to is
# replaced and kept beside it; the page says so.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/account_relay.rs
S=crates/aibd/src/seats.rs
W=apps/web/dist/ws.js
# the test names written out: the knife contract reads only $1..$9
k() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_seat_with_its_conversation_keeps_its_account_until_that_one_is_at_its_limit \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_with_its_conversation_keeps_its_account_until_that_one_is_at_its_limit; }
s() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail seats::tests::a_seat_moved_to_another_account_takes_its_whole_conversation \
  -- cargo test -p aibd --locked --lib seats::tests::a_seat_moved_to_another_account_takes_its_whole_conversation; }
w() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_says_the_order_is_the_only_rule \
  -- cargo test -p aibd --locked --test limit_card_page the_page_says_the_order_is_the_only_rule; }
# KV1 a resumed seat follows the order like a new one (reason: resumed_seat_moved)
k $'    if keeps_conversation\n        && !back_to_pin' $'    if keeps_conversation && false\n        && !back_to_pin'
# KV2 a resumed seat stays on an account at its limit (reason: kept_at_limit)
k $'        && !book.full(&cur, now)\n        && usable(&cur)' $'        && (!book.full(&cur, now) || true)\n        && usable(&cur)'
# KV3 a resumed seat stays on an account not usable here (reason: kept_when_unusable)
k '        && usable(&cur)' '        && (usable(&cur) || true)'
# KV4 a resumed seat stays on a deleted account (reason: kept_when_deleted)
k '        && book.ordered_with(family_name, Some(seat_id)).contains(&cur)' '        && (book.ordered_with(family_name, Some(seat_id)).contains(&cur) || true)'
# KV5 an older copy in the folder it goes to is resumed (reason: older_copy_resumed)
s 'if s > d)' 'if s < d)'
# KV6 the older copy is dropped, not kept (reason: older_copy_not_kept)
s 'std::fs::rename(&dest, &kept).is_err()' 'std::fs::remove_file(&dest).map(|_| &kept).is_err()'
# KV7 the oldest of the other folders is carried (reason: older_folder_carried)
s '.max_by_key(|(_, p)| std::fs::metadata(p).and_then(|m| m.modified()).ok())' '.min_by_key(|(_, p)| std::fs::metadata(p).and_then(|m| m.modified()).ok())'
# KV8 a copy there is written over whatever its age (reason: written_over)
s $'            if !older {\n                return false;' $'            if !older && false {\n                return false;'
# KV9 the card does not say a seat with a conversation stays (reason: kept_conversation_not_said)
w 'running ones and ones with a conversation stay' 'running ones stay'
# KV10 (afb95 REVIEW-limitrejoin N) a folder made through a link out of the new account written into (reason: carried_through_a_link)
s '        (Ok(d), Ok(t)) if d.starts_with(&t)' '        (Ok(d), Ok(t)) if d.starts_with(&t) || d.exists()'
