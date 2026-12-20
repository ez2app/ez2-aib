#!/usr/bin/env bash
# aib-knives: os=any
# X1–X12 (18992 12-15; DESIGN-r40-chat-backend-18992-1215 §2, afb95 REVIEW §2): thread_react takes
# the page's eight emoji as whole strings (N3); a post of its own thread only, in reply_to's order
# (M1), both sides; a user folder page refused; one row per post, sender and emoji; off removes
# it; thirty a minute; it posts and calls no one (N1); a post's rx is its own.
# Not knifed: react_as's own host-seat fence (a host seat's token never reaches it: the C18 act
# gate refuses thread_react first, tests/host_seat_tools_only.rs REFUSED).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/threads.rs
S=crates/aib-store/src/threads.rs
# the test names written out: the knife contract reads only $1..$9
e2e() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail an_emoji_on_a_post_of_its_own_thread_once_and_calling_no_one \
  -- cargo test -p aibd --locked --test threads_react an_emoji_on_a_post_of_its_own_thread_once_and_calling_no_one; }
unit() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$2" "$3" \
  --expect-fail "threads::tests::$1" \
  -- cargo test -p aibd --locked --lib "threads::tests::$1"; }
# X1 any emoji taken (reason: emoji_list)
e2e crates/aibd/src/threads.rs '    if !REACT_EMOJI.contains(&emoji) && emoji != AGREE {' '    if !REACT_EMOJI.contains(&emoji) && emoji != AGREE && emoji.len() > 99 {'
# X2 ❤ normalized: U+FE0F dropped from the list (reason: menu_differs)
unit the_emoji_are_the_pages_menu '    "\u{2764}\u{FE0F}",' '    "\u{2764}",'
# X3 another thread's post taken (reason: react_other_thread_told_apart)
e2e crates/aibd/src/threads.rs '    if let Err((status, code)) = reply_target(row.as_ref(), &t.thread_id) {' '    if let Err((status, code)) = reply_target(row.as_ref(), &row.as_ref().map(|r| r.thread_id.clone()).unwrap_or_default()) {'
# X4 stricter, the other side: a post of this thread refused (reason: react_refused)
e2e crates/aibd/src/threads.rs '    if let Err((status, code)) = reply_target(row.as_ref(), &t.thread_id) {' '    if let Err((status, code)) = reply_target(row.as_ref(), &t.thread_id).and(reply_target(None, "")) {'
# X5 a user folder page reacts (reason: user_page_reacts)
e2e crates/aibd/src/threads.rs $'    if s.is_person() && s.safe {\n        return refuse(\n            StatusCode::FORBIDDEN,\n            "react_built_in_page_only",' $'    if s.is_person() && s.safe && false {\n        return refuse(\n            StatusCode::FORBIDDEN,\n            "react_built_in_page_only",'
# X6 two emoji of one sender share a row (reason: rx_count)
e2e crates/aib-store/src/threads.rs '    PRIMARY KEY (message_id, by, emoji)' '    PRIMARY KEY (message_id, by)'
# X7 off removes nothing (reason: off changed)
e2e crates/aib-store/src/threads.rs '                     WHERE message_id = ?1 AND thread_id = ?2 AND by = ?3 AND emoji = ?4",' '                     WHERE message_id = ?1 AND thread_id = ?2 AND by = ?3 AND emoji = ?4 AND 0",'
# X8 no pace in the act (reason: react_never_paced)
e2e crates/aibd/src/threads.rs '    if !react_fits(&rx_by, &t.thread_id, now_unix()) {' '    if !react_fits(&rx_by, &t.thread_id, now_unix()) && false {'
# X9 the pace one late (reason: react_never_paced at 30)
unit thirty_reactions_a_minute_and_a_minute_frees_them '    if seen.len() >= REACT_PER_MINUTE {' '    if seen.len() > REACT_PER_MINUTE {'
# X10 a reaction posts and calls (reason: react_posted / react_called)
e2e crates/aibd/src/threads.rs '    let rx_by = s.key.clone();' $'    let _ = send_as(st.clone(), s.clone(), json!({"type": SEND, "thread_id": t.thread_id, "body": emoji, "to": "all"})).await;\n    let rx_by = s.key.clone();'
# X11 rx not given (reason: rx_of_another_post)
unit a_posts_reactions_are_its_own '        m.insert("rx".into(), json!(mine));' '        m.insert("rx_x".into(), json!(mine));'
# X12 another post's reactions shown (reason: rx_of_another_post)
unit a_posts_reactions_are_its_own '        .filter(|r| r.message_id == message_id)' '        .filter(|r| r.message_id == message_id || !r.by.is_empty())'
echo "knives-thread-react: 全咬"
