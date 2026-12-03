#!/usr/bin/env bash
# aib-knives: os=unix
# migration 0007 (ebab8 11-29 10:19): seat_meta keeps a host seat; Andy's approved host open was a 500 on 0006's CHECK.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
sm() { python3 -I scripts/knife.py migrations/0007_seat_host.sql "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-store --locked --lib "migrate::tests::$3"; }
# 0008 (site seat) rebuilds seat_meta again and its CHECK is the one in force: a knife on 0007's
# CHECK alone is undone by 0008 (#913 round 2). sm knives 0007 and is caught by the site test,
# which builds a database at 0007; s8 knives 0008, the definition every later test meets.
s8() { python3 -I scripts/knife.py migrations/0008_seat_site.sql "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-store --locked --lib "migrate::tests::$3"; }
sh() { python3 -I scripts/knife.py migrations/0008_seat_site.sql "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seats_page_host_writes "$3"; }
# SH1 0007 still refuses host: a database at 0007 cannot hold the host seat the site test writes
sm "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host'))," "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work')), -- knife" \
   rebuilding_seat_meta_for_site_keeps_its_rows
# SH1b the CHECK in force (0008) refuses host: the host migration test goes red
s8 "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host', 'site'))," "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'site')), -- knife" \
   rebuilding_seat_meta_for_host_keeps_its_rows
# SH2 the same seen from aibd: a mode an open lets past is refused by the store
sh "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host', 'site'))," "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'site')), -- knife" \
   every_mode_an_open_lets_past_is_one_seat_meta_keeps
# SH3 the same on the page's whole walk: the approved open is not written as host
sh "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host', 'site'))," "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'site')), -- knife" \
   an_approved_host_seat_is_written_as_host_with_its_container
# SH4 the rebuild in force (0008) drops the resume index: the host test finds it lost. Knifing
# 0007's index instead makes 0008's DROP INDEX fail, red for the wrong reason (3e53b / f163c #913)
s8 "CREATE INDEX seat_meta_resume ON seat_meta (resume_id) WHERE resume_id IS NOT NULL;" "/* knife: no index */" \
   rebuilding_seat_meta_for_host_keeps_its_rows
# SH5 0007's CHECK lets any word in: the site test finds site already taken at 0007
sm "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host'))," "    mode         TEXT, -- knife" \
   rebuilding_seat_meta_for_site_keeps_its_rows
# SH5b the CHECK in force (0008) lets any word in: the host test's other words get in
s8 "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host', 'site'))," "    mode         TEXT, -- knife" \
   rebuilding_seat_meta_for_host_keeps_its_rows
# SH6 the rebuild drops a row (3e53b REVIEW-hostdb N1): the NULL-mode seat is left behind
sm "    FROM seat_meta;" "    FROM seat_meta WHERE mode IS NOT NULL; -- knife" \
   rebuilding_seat_meta_for_host_keeps_its_rows
# migration 0008 (site seat, ebab8 12-02 00:37) had no knife of its own (3e53b / f163c #913)
# ST1 0008 still refuses site
s8 "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host', 'site'))," "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host')), -- knife" \
   rebuilding_seat_meta_for_site_keeps_its_rows
# ST2 0008 lets any word in
s8 "    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host', 'site'))," "    mode         TEXT, -- knife" \
   rebuilding_seat_meta_for_site_keeps_its_rows
# ST3 0008 drops a row: the NULL-mode seat is left behind
s8 "    FROM seat_meta;" "    FROM seat_meta WHERE mode IS NOT NULL; -- knife" \
   rebuilding_seat_meta_for_site_keeps_its_rows
# ST4 0008 does not make the resume index again
s8 "CREATE INDEX seat_meta_resume ON seat_meta (resume_id) WHERE resume_id IS NOT NULL;" "/* knife: no index */" \
   rebuilding_seat_meta_for_site_keeps_its_rows
