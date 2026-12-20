#!/usr/bin/env bash
# aib-knives: os=any
# C1–C11 (18992 12-15; DESIGN-r40-chat-backend-18992-1215 §4, afb95 REVIEW §4): a council put back
# only where it was opened from a thread; its posts call no one, once each, the answers only of
# its own member seats, a long one cut at a character; the built-in page alone opens one, with
# the thread's seats; its posts are not in the thread's pace (§7-6).
# Not knifed: the asking post's own idempotency key and the council's opening itself (they need
# AI Dev Flow's plugin and an item: dev_flow_council's own tests and knives hold the opening).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/threads_council.rs
# the test names written out: the knife contract reads only $1..$9
unit() { python3 -I scripts/knife.py "$2" "$3" "$4" \
  --expect-fail "threads_council::tests::$1" \
  -- cargo test -p aibd --locked --lib "threads_council::tests::$1"; }
e2e() { python3 -I scripts/knife.py crates/aibd/src/threads_council.rs "$1" "$2" \
  --expect-fail a_thread_council_is_the_built_in_pages_with_the_threads_seats \
  -- cargo test -p aibd --locked --test threads_council a_thread_council_is_the_built_in_pages_with_the_threads_seats; }
# C1 every council put back, linked or not (reason: unlinked_put_back)
unit a_council_that_stops_says_why_and_one_not_from_a_thread_puts_nothing crates/aibd/src/threads_council.rs '    let Ok(Some((thread, ask))) = db.council_thread(council) else {' '    let Ok(Some((thread, ask))) = db.council_thread(council).map(|x| x.or(Some(("t_0123456789abcdef".to_owned(), "q_x".to_owned())))) else {'
# C2 a put-back post calls someone (reason: council_post_calls)
unit a_council_from_a_thread_puts_its_answers_and_end_back_once_and_calls_no_one crates/aibd/src/threads_council.rs '        ("to", json!([])),' '        ("to", json!(["seat:seat_a"])),'
# C3 a user folder page opens one (reason: user_page_opens_a_council)
e2e '    if s.safe || !s.is_person() {' '    if (s.safe || !s.is_person()) && false {'
# C4 a member not of the thread taken (reason: not_a_member_taken)
e2e '        if !thread_members.contains(&key) {' '        if !thread_members.contains(&key) && key.is_empty() {'
# C5 no cut (reason: cut_too_long)
unit a_long_answer_is_cut_at_a_character_with_a_note crates/aibd/src/threads_council.rs '    if text.len() <= BODY_MAX {' '    if text.len() <= BODY_MAX * 4 {'
# C6 a put-back post written again on a retry (reason: answer_count)
unit a_council_from_a_thread_puts_its_answers_and_end_back_once_and_calls_no_one crates/aibd/src/threads_council.rs '            &format!("council:{council}:answer:{}", a.member),' '            &format!("council:{council}:answer:{}:{}", a.member, crate::sessions::new_id("").unwrap_or_default()),'
# C7 the council's posts in the pace (reason: council_posts_paced)
unit a_councils_posts_are_not_in_the_pace crates/aib-store/src/threads.rs "             AND coalesce(json_extract(item, '\$.auto'), '') != 'council'" "             AND coalesce(json_extract(item, '\$.auto'), '') != 'council_x'"
# C8 an answer of one not a member seat put back in a seat's name (reason: answer_count)
unit a_council_from_a_thread_puts_its_answers_and_end_back_once_and_calls_no_one crates/aibd/src/threads_council.rs '            .any(|m| m.member == a.member && m.kind == MEMBER_SEAT);' '            .any(|m| m.member == a.member);'
# C9 a conclusion's seat written seat:seat:<id> (b58db 12-16 on r40w; reason: conclusion_not_as_summarizer)
python3 -I scripts/knife.py crates/aibd/src/threads_council.rs '            format!("seat:{}", bare(&c.by))' '            format!("seat:{}", c.by)' \
  --expect-fail a_council_from_the_chat_comes_back_into_the_thread_with_answers_and_a_conclusion \
  -- cargo test -p aibd --locked --test threads_council_run a_council_from_the_chat_comes_back_into_the_thread_with_answers_and_a_conclusion
# C10 the person's call on the conclusion not put back in the thread (9ad07 12-16; reason: review_not_back_once)
python3 -I scripts/knife.py crates/aibd/src/threads_council.rs '        .find(|m| m.member.is_empty() && [CN_YOU_OK, CN_YOU_BACK].contains(&m.kind.as_str()))' '        .find(|m| !m.member.is_empty() && [CN_YOU_OK, CN_YOU_BACK].contains(&m.kind.as_str()))' \
  --expect-fail a_council_from_the_chat_comes_back_into_the_thread_with_answers_and_a_conclusion \
  -- cargo test -p aibd --locked --test threads_council_run a_council_from_the_chat_comes_back_into_the_thread_with_answers_and_a_conclusion
# C11 the call's words not the conclusion's way (reason: review_words)
python3 -I scripts/knife.py crates/aibd/src/threads_council.rs '        Some("revise") => "你決定:照結論修改",' '        Some("revise") => "你決定:照結論開工",' \
  --expect-fail a_council_from_the_chat_comes_back_into_the_thread_with_answers_and_a_conclusion \
  -- cargo test -p aibd --locked --test threads_council_run a_council_from_the_chat_comes_back_into_the_thread_with_answers_and_a_conclusion
echo "knives-thread-council: 全咬"
