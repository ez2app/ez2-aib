#!/usr/bin/env bash
# aib-knives: os=any
# AF1–AF14 (18992 12-15; DESIGN-page-perf-backend `after=`, 9ad07): a thread read with
# after=<post id> has only the posts written after it, oldest first, and says `after` back; the id
# is checked as reply_to's is (another thread's or none 404 after_not_found, a delivery row or a
# bad form 400 after_not_a_post), cursor with it 400; a seat's thread_view takes it; the version
# names it in capabilities.reads.
# Not knifed: more_after on the aibd side (a page of 100 posts in one test); the store's `more`
# is (AF3).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
S=crates/aib-store/src/threads.rs
F=crates/aibd/src/threads.rs
# the test names written out: the knife contract reads only $1..$9
store() { python3 -I scripts/knife.py crates/aib-store/src/threads.rs "$1" "$2" \
  --expect-fail the_posts_after_one_are_only_the_newer_ones_in_the_order_written \
  -- cargo test -p aib-store --locked --test messages the_posts_after_one_are_only_the_newer_ones_in_the_order_written; }
e2e() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_read_after_a_post_has_only_the_newer_posts \
  -- cargo test -p aibd --locked --test threads_after a_read_after_a_post_has_only_the_newer_posts; }
# AF1 the post itself in it (reason: after_wrong)
store '             AND rowid > ?2 ORDER BY rowid ASC LIMIT ?3"' '             AND rowid >= ?2 ORDER BY rowid ASC LIMIT ?3"'
# AF2 the newest instead of the next ones (reason: after_not_oldest_first)
store '             AND rowid > ?2 ORDER BY rowid ASC LIMIT ?3"' '             AND rowid > ?2 ORDER BY rowid DESC LIMIT ?3"'
# AF3 more lost (reason: more_after_lost)
store $'        v.truncate(limit as usize);\n        Ok((v, more))' $'        v.truncate(limit as usize);\n        let more = more && v.is_empty();\n        Ok((v, more))'
# AF4 delivery rows in it (reason: after_wrong)
store $'            "SELECT {COLS} FROM messages WHERE thread_id = ?1 AND to_key = ?1\n             AND rowid > ?2' $'            "SELECT {COLS} FROM messages WHERE thread_id = ?1\n             AND rowid > ?2'
# AF5 a delivery row taken as the edge (reason: after_not_a_post)
e2e crates/aibd/src/threads.rs '            Some(a) => match reply_target(db.get(a)?.as_ref(), &tid) {' $'            Some(a) => match reply_target(db.get(a)?.as_ref(), &tid)\n                .or_else(|e| if e.0 == StatusCode::BAD_REQUEST { Ok(()) } else { Err(e) })\n            {'
# AF6 another thread's post taken as the edge (reason: after_not_found)
e2e crates/aibd/src/threads.rs '            Some(a) => match reply_target(db.get(a)?.as_ref(), &tid) {' $'            Some(a) => match reply_target(db.get(a)?.as_ref(), &tid)\n                .or_else(|e| if e.1 == REPLY_NOT_FOUND { Ok(()) } else { Err(e) })\n            {'
# AF7 a delivery row said not found (reason: after_not_a_post)
e2e crates/aibd/src/threads.rs '        Some(Err(StatusCode::BAD_REQUEST)) => {' '        Some(Err(StatusCode::IM_A_TEAPOT)) => {'
# AF8 cursor and after both taken (reason: cursor_and_after)
e2e crates/aibd/src/threads.rs '        (Some(_), Some(_)) => Err((' '        (Some(_), Some(_)) if false => Err(('
# AF9 a bad form read (reason: after_not_a_post)
e2e crates/aibd/src/threads.rs '        (_, Some(a)) if !post_id_ok(&a) => Err((' '        (_, Some(a)) if !post_id_ok(&a) && a.is_empty() => Err(('
# AF10 after not said back (reason: after_not_said)
e2e crates/aibd/src/threads.rs '                o.insert("after".into(), json!(a));' '                o.insert("after".into(), json!(a.is_empty()));'
# AF11 after not used: the whole read (reason: after_wrong)
e2e crates/aibd/src/threads.rs '    let newer = after.clone();' '    let newer = after.clone().filter(|_| false);'
# AF12 a seat's thread_view not given it (reason: seat_after_wrong)
e2e crates/aibd/src/threads.rs '            let after = body.get("after").and_then(Value::as_str).map(str::to_owned);' '            let after = body.get("after").and_then(Value::as_str).map(str::to_owned).filter(String::is_empty);'
# AF13 the page's GET not given it (reason: after_wrong)
e2e crates/aibd/src/messages.rs 'view_as(st, s, &thread_id, q.cursor, q.after)' 'view_as(st, s, &thread_id, q.cursor, q.after.filter(|_| false))'
# AF14 the version does not name it (reason: reads_not_named)
python3 -I scripts/knife.py crates/aibd/src/workspace.rs $'pub const READS: &[&str] = &[\n    "thread_after",\n' $'pub const READS: &[&str] = &[\n' \
  --expect-fail workspace::tests::version_names_what_opens_and_what_a_page_types_into \
  -- cargo test -p aibd --locked --lib workspace::tests::version_names_what_opens_and_what_a_page_types_into
echo "knives-thread-after: 全咬"
