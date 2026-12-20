#!/usr/bin/env bash
# aib-knives: os=unix
# CK1–CK21 (18992; 5b560 12-09 「收藏只要升級或重開就不見」, IFACE-chat-tools-aibd-a9136-1121 rows 14–20):
# aibd keeps the chat tools' sent history and favourites in one owner-only file; still there after
# aibd starts again; the built-in page only; nothing that looks like a token is kept. Each, broken,
# turns its own test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per test target
ck() { python3 -I scripts/knife.py crates/aibd/src/chat_keep.rs "$1" "$2" --expect-fail "chat_keep::tests::$3" \
  -- cargo test -p aibd --locked --lib "chat_keep::tests::$3"; }
ci() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test chat_keep "$3"; }
# CK1 kept only in memory: the file is written somewhere a restart does not read
ck '    crate::platform::write_private_file(&path(dir), &bytes)' '    crate::platform::write_private_file(&path(dir).with_extension("gone"), &bytes)' what_is_kept_is_read_back_from_the_file_after_a_restart
# CK2 the built-in page's send is not kept (what the page fell back to its memory for)
ci '    if !page.carried && !held_as_user_page(&page).await && !late {' '    if !page.carried && !held_as_user_page(&page).await && !late && false {' sent_history_and_favourites_are_there_after_aibd_starts_again
# CK3 a user folder page reads and changes the favourites
ci '            if keep_from_user_page {' '            if keep_from_user_page && false {' sent_history_and_favourites_are_there_after_aibd_starts_again
# CK4 a user folder page's send is kept as the person's
ci '    if !page.carried && !held_as_user_page(&page).await && !late {' '    if !page.carried || held_as_user_page(&page).await && !late {' sent_history_and_favourites_are_there_after_aibd_starts_again
# CK5 the token rule matches nothing (b58db r45 N3: secretish is three rules now; the prefixed-token one, re-anchored)
ck '    pre.is_match(t)' '    (pre.is_match(t) && t.is_empty())' text_that_looks_like_a_token_is_never_written
# CK6 a sent token is kept in the history
ck '    if t.is_empty() || t.len() > TEXT_MAX || secretish(t) {' '    if t.is_empty() || t.len() > TEXT_MAX || (secretish(t) && t.is_empty()) {' text_that_looks_like_a_token_is_never_written
# CK7 a token is kept as a favourite
ck '    if secretish(text) {' '    if secretish(text) && text.is_empty() {' text_that_looks_like_a_token_is_never_written
# CK8 a token is kept as a tag
ck '    if secretish(&t) {' '    if secretish(&t) && t.is_empty() {' text_that_looks_like_a_token_is_never_written
# CK9 more than 100 sent texts kept
ck '    while d.history.len() > HISTORY_MAX {' '    while d.history.len() > HISTORY_MAX + 1 {' the_acts_keep_their_limits_and_shapes
# CK10 more than 50 favourites given at once
ck '        None | Some(Value::Bool(false)) => FAV_LIST_MAX,' '        None | Some(Value::Bool(false)) => FAV_LIST_MAX + 1,' the_acts_keep_their_limits_and_shapes
# CK17 all: true gives only 50 (the page loses the 51st on)
ck '        Some(Value::Bool(true)) => FAV_KEEP_MAX,' '        Some(Value::Bool(true)) => FAV_LIST_MAX,' the_acts_keep_their_limits_and_shapes
# CK11 a file that cannot be read is written over (what the person kept is lost)
ck '        Err(e) => Err(not_format(&e, unreadable)),' '        Err(e) => Ok(Doc { version: u32::from(not_format(&e, unreadable).0 > 0), ..Doc::default() }),' a_file_that_cannot_be_read_is_left_as_it_is
# CK12 the file is readable by others
ck '    crate::platform::write_private_file(&path(dir), &bytes)' '    std::fs::write(path(dir), &bytes)' the_file_is_the_owners_only
# CK13 a favourite with no message is refused (a paste, the person's own words: page memory only)
ck '            None | Some(Value::Null) => Ok(String::new()),' '            None | Some(Value::Null) => Err(bad("message_id and seat_id are ids")),' edits_moves_and_categories_are_kept_in_the_file
# CK14 an edit is not written
ck '    if changed {' '    if changed && body.is_null() {' edits_moves_and_categories_are_kept_in_the_file
# CK15 the order is not written (a move is lost)
ck '    d.favorites.insert(to, f);' '    d.favorites.insert(from.min(to).max(from), f);' edits_moves_and_categories_are_kept_in_the_file
# CK16 more than 50 categories kept
ck '    if list.len() > CATS_MAX {' '    if list.len() > CATS_MAX + 1 {' edits_moves_and_categories_are_kept_in_the_file
# CK18 a pairing carried over an update reads the favourites (9ad07 REVIEW-pr976-f8946ab41e N; 5b560 L2 b)
ci '            if keep_from_carried {' '            if keep_from_carried && false {' sent_history_and_favourites_are_there_after_aibd_starts_again
# CK19 a carried pairing is told page_only, not pair_carried (the page cannot say 「請重新配對」)
ci '                    "pair_carried", // chat-keep: a carried pairing pairs again' '                    "page_only", // chat-keep: a carried pairing pairs again' sent_history_and_favourites_are_there_after_aibd_starts_again
# CK20 a work seat may read chat-keep.json (9ad07 REVIEW-pr976-f8946ab41e L1)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    crate::chat_keep::FILE,' '    crate::person::PERSON_FILE,' \
  --expect-fail seats::tests::a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder \
  -- cargo test -p aibd --locked --lib seats::tests::a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# CK21 a carried pairing's send is kept as the person's (9ad07 REVIEW-pr976-f8946ab41e N1)
ci '    if !page.carried && !held_as_user_page(&page).await && !late {' '    if !(page.carried && false) && !held_as_user_page(&page).await && !late {' sent_history_and_favourites_are_there_after_aibd_starts_again
echo "knives-chat-keep: 全咬"
