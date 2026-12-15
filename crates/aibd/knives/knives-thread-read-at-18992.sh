#!/usr/bin/env bash
# aib-knives: os=any
# RD1–RD9 (18992 12-15; DESIGN-r40-chat-backend-18992-1215 §5, afb95 REVIEW §5): a read move
# forward is kept with its time; a post's read_at names each reader's first move at or past it,
# null for a mark from before (never now); a read back moves nothing; read_by is unchanged; the
# person's times to the built-in page only unless AIBD_READ_AT_TO_ALL=1 (9ad07, afb95 M1).
# Not knifed: the moves dropped with the texts after BODY_KEEP_DAYS (reconcile at start; no test
# waits 90 days).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/threads.rs
# the test names written out: the knife contract reads only $1..$9
unit() { python3 -I scripts/knife.py "$F" "$1" "$2" \
  --expect-fail threads::tests::a_readers_time_is_its_first_move_at_or_past_the_post \
  -- cargo test -p aibd --locked --lib threads::tests::a_readers_time_is_its_first_move_at_or_past_the_post; }
e2e() { python3 -I scripts/knife.py "$F" "$1" "$2" \
  --expect-fail a_readers_time_is_when_it_first_read_up_to_the_post \
  -- cargo test -p aibd --locked --test threads_react a_readers_time_is_when_it_first_read_up_to_the_post; }
# RD1 a read back moves the mark too (reason: read_back_moved_the_mark)
e2e '            (true, _) => {}' '            (true, _) => db.set_read_mark(&tid, &me, &p.message_id)?,'
# RD2 the latest move, not the earliest (reason: not_the_first_move)
unit '            .find(|(who, moved_to, _)| *who == r && *moved_to >= p)' '            .rfind(|(who, moved_to, _)| *who == r && *moved_to >= p)'
# RD3 no kept move: a time made up (reason: no_move_not_null)
unit '        at.insert(r, first.unwrap_or(Value::Null));' '        at.insert(r, first.unwrap_or(json!("now")));'
# RD4 a move earlier than the post named (reason: an_earlier_move_named)
unit '            .find(|(who, moved_to, _)| *who == r && *moved_to >= p)' '            .find(|(who, moved_to, _)| *who == r && *moved_to >= p.min(1))'
# RD5 the move not kept (reason: move_not_kept)
e2e '                db.move_read_mark(&tid, &me, &p.message_id, a, &when, now_unix())?;' '                db.set_read_mark(&tid, &me, &p.message_id)?;
                let _ = (a, &when);'
who() { python3 -I scripts/knife.py "$F" "$1" "$2" \
  --expect-fail threads::tests::the_persons_read_times_are_the_built_in_pages \
  -- cargo test -p aibd --locked --lib threads::tests::the_persons_read_times_are_the_built_in_pages; }
# RD6 the person's time shown to a seat (9ad07 / afb95 §5 M1; reason: person_time_to_a_seat)
e2e '        if r.starts_with("human:") && !person_times {' '        if r.starts_with("human:") && !person_times && r.is_empty() {'
# RD7 stricter, the other side: the built-in page not shown it (reason: built_in_page_refused)
who '    (s.is_person() && !s.safe) || to_all' '    (s.is_person() && !s.safe && to_all) || to_all'
# RD8 a user folder page shown it (reason: person_time_to_user_page)
who '    (s.is_person() && !s.safe) || to_all' '    (s.is_person() || !s.safe) && (s.is_person() || to_all)'
# RD9 the switch not read (reason: switch_not_read)
who '    (s.is_person() && !s.safe) || to_all' '    (s.is_person() && !s.safe) || (to_all && s.is_person())'
echo "knives-thread-read-at: 全咬"
