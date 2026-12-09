#!/usr/bin/env bash
# aib-knives: os=any
# PH1–PH8 (aeb5c 12-09, Andy r7: the seat rings at the top kept bouncing under the mouse): the ring stays 30 px and its name /
# buttons float right under it (absolute, z-index), so the row is neither pushed nor covered (9ad07 REVIEW-pr980 L1); it
# opens 120 ms after the mouse comes in and closes 250 ms after it leaves, stays put while the mouse is inside, and a redraw keeps it open (.hov from S.ppHov);
# no native title / logo .tip on the capsule. Each, broken, turns the_page_is_checked_without_a_browser
# (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PH1 the open ring grows inside the row again and pushes the rings to its right (red on pp_capsule_pushes_row)
k apps/web/dist/ws.css '.pp .ppi.hov,.pp .ppi:focus-within{width:30px;height:30px;box-sizing:border-box}' '.pp .ppi.hov,.pp .ppi:focus-within{width:max-content;height:30px;box-sizing:border-box}'
# PH8 the name / buttons sit in the row and cover the rings to the right (9ad07 REVIEW-pr980 L1) (red on pp_capsule_covers_row)
k apps/web/dist/ws.css '.pp .ppi .ppx{position:absolute;top:calc(100% + 6px);left:-2px;' '.pp .ppi .ppx{position:absolute;top:0;left:30px;'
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
