#!/usr/bin/env bash
# aib-knives: os=any
# TP1–TP7: the pending list is as high as the room above its tab; the page scrolled, the list was measured again and its buttons moved
# away from under the press (16 px measured), so the press fell beside them. While the list is open its buttons stay where they are.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# TP1 the list grows as the page scrolls (red on pop_button_moves_when_room_grows)
k apps/web/dist/ws.js "h = m ? Math.min(room, m + (live ? s0 : 0)) : room;" "h = room;"
# TP2 a lower list does not scroll its content back (red on pop_button_moves_when_room_shrinks)
k apps/web/dist/ws.js "if (live && m && d) L.scrollTop = s0 - d;" ""
# TP3 the room that can be made up for is not used (red on pop_never_grows_back)
k apps/web/dist/ws.js "m + (live ? s0 : 0)" "m"
# TP4 a small list grows under a held press (red on small_pop_jumps_under_a_press)
k apps/web/dist/ws.js "if (PRESS.at) return tabPopScroll(); S.tpH = null;" "S.tpH = null;"
# TP5 a small list never gets the room (red on small_pop_stays_small)
k apps/web/dist/ws.js "S.tpT = setTimeout(tabPopRest, TAB_POP_REST);" "S.tpT = setTimeout(tabPopScroll, TAB_POP_REST);"
# TP6 the list changes side while it is open (red on pop_changes_side_while_open)
k apps/web/dist/ws.js "top = was ? !was.dn : up >=" "top = up >="
# TP7 a list opened again keeps the old place (red on pop_keeps_the_old_place_when_reopened)
k apps/web/dist/ws.js "if (!b) { S.tpH = null; return; }" "if (!b) return;"
