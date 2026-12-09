#!/usr/bin/env bash
# aib-knives: os=any
# PH1–PH7 (aeb5c 12-09, Andy r7: the seat rings at the top kept bouncing under the mouse): the open capsule floats over its
# neighbours instead of pushing the row (fixed-width .ppw, z-index, max-content); it opens 120 ms after the mouse comes in
# and closes 250 ms after it leaves, stays put while the mouse is inside, and a redraw keeps it open (.hov from S.ppHov);
# no native title / logo .tip on the capsule. Each, broken, turns the_page_is_checked_without_a_browser
# (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PH1 the open capsule pushes the row again: the ring's slot grows with it (red on pp_capsule_pushes_row)
k apps/web/dist/ws.css '.pp .ppw{flex:none;width:30px}' '.pp .ppw{flex:none}'
# PH2 no enter delay: opens on the first pointerover (red on pp_hover_no_enter_delay)
k apps/web/dist/ws.js '}, id ? PP_IN : PP_OUT);' '}, id ? 0 : PP_OUT);'
# PH3 moving inside the open capsule re-arms it (red on pp_hover_retriggers_inside)
k apps/web/dist/ws.js "    if (id === (S.ppHov || '')) return; // 還在同一顆膠囊裡" "    if (id === (S.ppHov || '') && !id) return; // 還在同一顆膠囊裡"
# PH4 no leave delay: closes the moment the mouse is out (red on pp_hover_no_leave_delay)
k apps/web/dist/ws.js '  const PP_IN = 120, PP_OUT = 250;' '  const PP_IN = 120, PP_OUT = 0;'
# PH5 a redraw draws the ring closed under the mouse (red on pp_render_drops_hov)
k apps/web/dist/ws.js "<span class=\"ppi\${S.ppHov === s.seat_id ? ' hov' : ''}\" data-pph=" '<span class="ppi" data-pph='
# PH6 the plain CSS :hover comes back (red on pp_css_hover_back)
k apps/web/dist/ws.css '.pp .ppi.hov .ppx,.pp .ppi:focus-within .ppx{' '.pp .ppi:hover .ppx,.pp .ppi.hov .ppx,.pp .ppi:focus-within .ppx{'
# PH7 the logo .tip shows under the capsule again (red on pp_tip_under_capsule)
k apps/web/dist/ws.css $'.pp .ppw{flex:none;width:30px}\n.pp .ppi .lg .tip{display:none}' '.pp .ppw{flex:none;width:30px}'
