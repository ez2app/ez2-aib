#!/usr/bin/env bash
# aib-knives: os=any
# EV1–EV13 (18992 12-15; DESIGN-page-perf-backend R1, b58db): GET /api/v1/events says
# latest_cursor in every answer; types= keeps those types and a short filtered read goes on from
# the latest; tail=1 is the last few, next the latest; a bad types / tail / a cursor with tail is
# refused, never read as every type; the version names them in capabilities.reads.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
S=crates/aib-store/src/lib.rs
A=crates/aibd/src/api.rs
# the test names written out: the knife contract reads only $1..$9
store() { python3 -I scripts/knife.py crates/aib-store/src/lib.rs "$1" "$2" \
  --expect-fail events_where_keeps_types_aggregate_and_bounds \
  -- cargo test -p aib-store --locked --test store events_where_keeps_types_aggregate_and_bounds; }
api() { python3 -I scripts/knife.py crates/aibd/src/api.rs "$1" "$2" \
  --expect-fail events_say_the_latest_and_keep_types_and_tail \
  -- cargo test -p aibd --locked --test guard events_say_the_latest_and_keep_types_and_tail; }
# EV1 types not kept (reason: types_not_kept)
store '                   AND (?4 IS NULL OR type IN (SELECT value FROM json_each(?4)))' '                   AND (?4 IS NULL OR type IN (SELECT value FROM json_each(?4)) OR 1)'
# EV2 past upto (reason: past_upto)
store 'WHERE global_seq > ?1 AND global_seq <= ?2' 'WHERE global_seq > ?1 AND global_seq <= ?2 + 100'
# EV3 tail the first ones (reason: tail_not_last)
store '        let order = if tail { "DESC" } else { "ASC" };' '        let order = if tail { "ASC" } else { "ASC" };'
# EV4 aggregate not kept (reason: aggregate_not_kept)
store '                   AND (?3 IS NULL OR aggregate_id = ?3)' '                   AND (?3 IS NULL OR aggregate_id = ?3 OR 1)'
# EV5 the latest one off (reason: empty_latest)
store '            c.query_row("SELECT COALESCE(MAX(global_seq), 0) FROM events", [], |r| {' '            c.query_row("SELECT COALESCE(MAX(global_seq), 0) - 1 FROM events", [], |r| {'
# EV6 latest not said (reason: latest_not_said)
api '                "latest_cursor": latest});' '                "latest_cursor": latest.min(0)});'
# EV7 a short filtered read stops at its last (reason: short_read_not_to_latest)
api '                (false, true, _, _) | (false, false, true, _) => upto.max(cursor),' '                (false, true, _, _) => upto.max(cursor),'
# EV8 a bad types read as every type (reason: bad_query_read)
api '        Some(None) => return bad("types"),' '        Some(None) => None,'
# EV9 a cursor with tail taken (reason: bad_query_read)
api '        Some(1) if q.cursor <= 0 => true,' '        Some(1) if q.cursor <= 0 || q.cursor > 0 => true,'
# EV10 upper case names taken (reason: bad_query_read)
api "                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))" "                .all(|b| matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' | b'-'))"
# EV11 an empty name taken (reason: bad_query_read)
api '        (1..=64).contains(&t.len())' '        (0..=64).contains(&t.len())'
# EV12 tail not passed on (reason: tail_not_last)
api 'store.events_where(cursor, upto, limit, id.as_deref(), types.as_deref(), tail)?' 'store.events_where(cursor, upto, limit, id.as_deref(), types.as_deref(), tail && false)?'
# EV13 the version does not name them (reason: reads_not_named)
python3 -I scripts/knife.py crates/aibd/src/workspace.rs $'    "events_tail",\n];' '];' \
  --expect-fail workspace::tests::version_names_what_opens_and_what_a_page_types_into \
  -- cargo test -p aibd --locked --lib workspace::tests::version_names_what_opens_and_what_a_page_types_into
echo "knives-events-read: 全咬"
