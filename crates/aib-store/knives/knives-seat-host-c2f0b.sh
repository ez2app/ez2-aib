#!/usr/bin/env bash
# aib-knives: os=unix
# migration 0007 (ebab8 11-29 10:19): seat_meta keeps a host seat; Andy's approved host open was a 500 on 0006's CHECK.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
sm() { python3 -I scripts/knife.py migrations/0007_seat_host.sql "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-store --locked --lib "migrate::tests::$3"; }
sh() { python3 -I scripts/knife.py migrations/0007_seat_host.sql "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seats_page_host_writes "$3"; }
# SH1 0007 still refuses host: the migration test goes red
sm "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host'))," "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work')), -- knife" \
   rebuilding_seat_meta_for_host_keeps_its_rows
# SH2 the same seen from aibd: a mode an open lets past is refused by the store
sh "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host'))," "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work')), -- knife" \
   every_mode_an_open_lets_past_is_one_seat_meta_keeps
# SH3 the same on the page's whole walk: the approved open is not written as host
sh "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host'))," "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work')), -- knife" \
   an_approved_host_seat_is_written_as_host_with_its_container
# SH4 the rebuild drops the resume index
sm "CREATE INDEX seat_meta_resume ON seat_meta (resume_id) WHERE resume_id IS NOT NULL;" "/* knife: no index */" \
   rebuilding_seat_meta_for_host_keeps_its_rows
# SH5 the CHECK lets any word in
sm "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host'))," "    mode         TEXT, -- knife" \
   rebuilding_seat_meta_for_host_keeps_its_rows
# SH6 the rebuild drops a row (3e53b REVIEW-hostdb N1): the NULL-mode seat is left behind
sm "    FROM seat_meta;" "    FROM seat_meta WHERE mode IS NOT NULL; -- knife" \
   rebuilding_seat_meta_for_host_keeps_its_rows
