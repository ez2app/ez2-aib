#!/usr/bin/env bash
# aib-knives: os=unix
# TY1–TY12 (18992 12-16; b58db via 9ad07 12-16, the stuck-alert page's stream): the event stream
# takes types= (the rule GET /api/v1/events reads it by) and sends only those types, stored or
# pushed; one naming only pushed types reads no stored event and listens to no unnamed push;
# from=now starts after the newest stored event; a bad types / from / cursor with from is refused.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/events_push.rs
# the test names written out: the knife contract reads only $1..$9
unit() { python3 -I scripts/knife.py crates/aibd/src/events_push.rs "$1" "$2" \
  --expect-fail events_push::tests::a_stream_sends_only_the_types_it_named \
  -- cargo test -p aibd --locked --lib events_push::tests::a_stream_sends_only_the_types_it_named; }
live() { python3 -I scripts/knife.py crates/aibd/src/events_push.rs "$1" "$2" \
  --expect-fail a_stream_from_now_sends_only_the_types_it_named \
  -- cargo test -p aibd --locked --test events_push a_stream_from_now_sends_only_the_types_it_named; }
# TY1 every type wanted (reason: other_type_sent)
unit '        self.0.as_ref().is_none_or(|v| v.iter().any(|x| x == t))' '        self.0.as_ref().is_none_or(|v| v.iter().any(|x| x == t)) || !t.is_empty()'
# TY2 pushed-only types still read the store (reason: pushed_only_reads_store)
unit '            .is_none_or(|v| v.iter().any(|x| !PUSHED_ONLY.contains(&x.as_str())))' '            .is_none_or(|v| v.iter().any(|x| !PUSHED_ONLY.contains(&x.as_str())) || true)'
# TY3 seat.watch not taken as pushed only (reason: pushed_only_reads_store)
# (PUSHED_ONLY has four types and one per line since 27dc7635d: the seat.watch line only, 18992 12-16)
unit '    crate::seat_watch::EVENT,' '    GREW_TYPE,'
# TY4 a types the events read refuses taken as every type (reason: bad_types_taken)
unit '            Some(None) => None,' '            Some(None) => Some(Self(None)),'
# TY5 grew listened to when not named (reason: unnamed_pushed_type_listened)
unit '        .filter(|_| kinds.wants(GREW_TYPE))' '        .filter(|_| kinds.wants(GREW_TYPE) || true)'
# TY6 seat.watch listened to when not named (reason: unnamed_pushed_type_listened)
unit '        if kinds.wants(crate::seat_watch::EVENT) && crate::seat_watch::reads(&c).await {' '        if (kinds.wants(crate::seat_watch::EVENT) || true) && crate::seat_watch::reads(&c).await {'
# TY7 a stored event of another type sent (reason: other_type_sent)
live '                        if !kinds.wants(&e.event_type) {' '                        if !kinds.wants(&e.event_type) && e.event_type.is_empty() {'
# TY8 from=now ignored: what was stored before is sent (reason: replayed_before_now)
live '    let mut cursor = start_at(&headers, newest.or(q.cursor));' '    let mut cursor = start_at(&headers, q.cursor.or(newest.filter(|_| false)));'
# TY9 a cursor with from=now taken (reason: bad_query_taken)
live '        (Some("now"), Some(_)) => return bad("cursor with from"),' '        (Some("now"), Some(_)) => true,'
# TY10 a from other than now taken (reason: bad_query_taken)
live '        (Some(_), _) => return bad("from"),' '        (Some(_), _) => false,'
# TY11 (b58db / 9ad07 12-16) a parameter the stream does not take is taken (reason: bad_query_taken)
live '#[serde(deny_unknown_fields)]' '#[serde(rename_all = "snake_case")]'
# TY12 a parameter that does not read is taken as none (reason: bad_query_taken)
live '    let Ok(Query(q)) = q else {' '    let Ok(Query(q)) = q.or_else(|_| serde_json::from_str("{}").map(Query)) else {'
