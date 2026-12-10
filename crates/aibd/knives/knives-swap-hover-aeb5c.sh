#!/usr/bin/env bash
# aib-knives: os=any
# VH1–VH5 (aeb5c 12-09, Andy r5: swapped aibd without reloading, the top-left hover still said r4): every aibd restart puts the
# new /api/v1/version into S.version and redraws, also after 「重新載入」 is already lit; a dropped event stream re-checks on the
# next tick; when the files differ a gold 「↻ 重新載入」 sits next to AIB. Each, broken, turns
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# VH1 once 「重新載入」 is lit the page stops looking (red on ver_swap_second_stale)
k apps/web/dist/ws.js '    if (VER.busy || Date.now() - VER.at < 30000) return;' '    if (VER.busy || S.newVer || Date.now() - VER.at < 30000) return;'
# VH2 the new S.version is kept but nothing is redrawn (red on ver_swap_not_redrawn)
k apps/web/dist/ws.js $'S.newVer = true;\n      render();' 'S.newVer = true;'
# VH3 a dropped stream waits the full 30 s (red on ver_stream_drop_not_rechecked)
k apps/web/dist/ws.js "    S.live = false; if (typeof VER === 'object') VER.at = 0; // aibd 重開" '    S.live = false; // aibd 重開'
# VH4 the reload button shows when nothing changed (red on brand_reload_without_new)
k apps/web/dist/ws.js "const brandReload = () => { if (!S.newVer) return '';" "const brandReload = () => { if (S.newVer !== false && !S.newVer) return '';"
# VH5 the light-card branch of brandHtml drops the reload button (red on brand_reload_not_wired)
k apps/web/dist/ws.js '${updCardHtml(n)}</div>` + brandReload();' '${updCardHtml(n)}</div>`;'
