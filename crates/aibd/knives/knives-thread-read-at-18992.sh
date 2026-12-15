#!/usr/bin/env bash
# aib-knives: os=any
# RD1–RD5 (18992 12-15; DESIGN-r40-chat-backend-18992-1215 §5, afb95 REVIEW §5): a read move
# forward is kept with its time; a post's read_at names each reader's first move at or past it,
# null for a mark from before (never now); a read back moves nothing; read_by is unchanged.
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
echo "knives-thread-read-at: 全咬"
