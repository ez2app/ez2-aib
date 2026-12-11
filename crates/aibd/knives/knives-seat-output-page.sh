#!/usr/bin/env bash
# aib-knives: os=any
# SO1-SO9: the page reads a long seat output by segments (API-seat-output-segments r2 §7): the last
# 500 lines first, earlier ones on scroll without a gap or a repeat, cut / changed / paused said, a
# file fetched only on a click and only under aibd's own name. All turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SO1 opening a seat reads from its first line (red on seg_loads_from_first_line)
k apps/web/dist/ws.js "      const r = await get(segBase(id) + '?limit=' + SEG_N);" "      const r = await get(segBase(id) + '?after=0&limit=' + SEG_N);"
# SO2 a batch read on scroll that does not end right before the first line shown passes (red on seg_scroll_up_gap_or_dup)
k apps/web/dist/ws.js "      if (!ok || (L.length && L[L.length - 1].n !== o.prev - 1)) o.gap = true;" ""
# SO3 a line sent twice is kept twice (red on seg_dup_kept)
k apps/web/dist/ws.js "for (const x of L) if (x.n > last && x.n < hi) { out.push(x); last = x.n; }" "for (const x of L) if (x.n < hi) { out.push(x); last = x.n; }"
# SO4 a segment cut short is not said (red on seg_cut_not_shown)
k apps/web/dist/ws.js "      if (g.state === 'cut') out.push(" "      if (false) out.push("
# SO5 a segment changed after it was kept is not said (red on seg_changed_not_shown)
k apps/web/dist/ws.js "      if (g.state === 'changed') out.push(" "      if (false) out.push("
# SO6 a paused store is not warned (red on seg_paused_not_warned)
k apps/web/dist/ws.js "    if (I && I.store && I.store.state === 'paused') out.push(" "    if (false) out.push("
# SO7 any file name is fetched (red on seg_file_name_not_checked)
k apps/web/dist/ws.js "    if (!sid || !OUT_FILE_RE.test(name)) return;" "    if (!sid) return;"
# SO8 lines are dropped while the person reads back (red on seg_dropped_while_reading_back)
k apps/web/dist/ws.js "    if (o.items.length > SEG_KEEP && !S.tlFree) {" "    if (o.items.length > SEG_KEEP) {"
# SO9 new lines read by segments do not wake the guide (red on seg_guide_not_nudged)
k apps/web/dist/ws.js "    if (n > 0 && typeof guideNudge === 'function') guideNudge();" ""
