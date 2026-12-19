#!/usr/bin/env bash
# aib-knives: os=any
# R1–R7 (18992 12-15; DESIGN-r40-chat-backend-18992-1215 §1, afb95 REVIEW §1): thread_send takes
# reply_to, a post of its own thread only; another thread's post or delivery row answers as no id
# at all (M1); this thread's delivery row is 400; the form is checked first (N1); a brought-back
# answer's reply_to stays aibd's; auto / doc / source stay refused; the MCP tool passes it on.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/threads.rs
# the test names written out: the knife contract reads only $1..$9
unit() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" \
  --expect-fail threads::tests::a_reply_names_a_post_of_its_own_thread_only \
  -- cargo test -p aibd --locked --lib threads::tests::a_reply_names_a_post_of_its_own_thread_only; }
e2e() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" \
  --expect-fail a_reply_points_at_a_post_of_its_own_thread \
  -- cargo test -p aibd --locked --test threads_reply a_reply_points_at_a_post_of_its_own_thread; }
# R1 another thread's post taken (reason: reply_other_thread_told_apart)
unit '    if p.thread_id != thread_id {' '    if p.thread_id != thread_id && p.to_key == "" {'
# R2 auto sent by a page or a seat (reason: aibd_field_sent)
e2e '    if ["doc", "source", "auto", "words_sha"]' '    if ["doc", "source", "words_sha"]'
# R3 a body's reply_to beside aibd's brought-back answer (reason: reply_beside_auto)
unit $'        Some(_) => return Err(REPLY_NOT_A_POST),\n    };\n    if auto {\n        return Err("field_not_allowed");' $'        Some(_) => return Err(REPLY_NOT_A_POST),\n    };\n    if auto && v.is_none() {\n        return Err("field_not_allowed");'
# R4 stricter, the other side: a post of this thread refused (reason: reply_same_thread_refused)
unit '    if p.to_key != thread_id {' '    if p.to_key == thread_id {'
# R5 the form not checked (reason: reply_id_form)
unit '        Some(Value::String(r)) if post_id_ok(r) => r.clone(),' '        Some(Value::String(r)) if post_id_ok(r) || !r.is_empty() => r.clone(),'
# R6 reply_to checked but not kept (reason: reply_not_kept)
e2e '        post_item.insert("reply_to".into(), json!(r));' '        post_item.insert("reply_to_x".into(), json!(r));'
# R7 the MCP tool drops it (reason: reply_to_not_passed)
python3 -I scripts/knife.py crates/aibd/src/ctl.rs \
  '        body["reply_to"] = args["reply_to"].clone();' '        body["reply_to_x"] = args["reply_to"].clone();' \
  --expect-fail ctl::tests::a_seat_posts_in_a_thread_and_calls_another_seat \
  -- cargo test -p aibd --locked --bin aibd ctl::tests::a_seat_posts_in_a_thread_and_calls_another_seat
echo "knives-thread-reply: 全咬"
