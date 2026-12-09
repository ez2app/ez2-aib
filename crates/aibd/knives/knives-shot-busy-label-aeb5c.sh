#!/usr/bin/env bash
# aib-knives: os=any
# SB1–SB4 (aeb5c 12-09, 5b560 r8 ④; Andy's 📸 pictures all carried the 「在螢幕上拖框選一塊…」 line): while the system
# crosshair is up nothing is written above the input (it would be in the picture); only the 📸 button reads
# 「選取中…」, and every way out (picked, Esc, refused, not a PNG) puts 「📸 截圖」 back. Each, broken, turns
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SB1 the hint line comes back above the input while picking (red on shot_hint_line_in_picture)
k apps/web/dist/ws.js "    CT.note = ''; CT.shooting = true; render();" "    CT.note = '在螢幕上拖框選一塊…'; CT.shooting = true; render();"
# SB2 the button stays on 「選取中…」 after the pick ends (red on restart_word, the earlier perm test's second 📸 refused while still picking, before shot_hint_line_in_picture)
k apps/web/dist/ws.js "await act('screen_capture', {}); } finally { CT.shooting = false; }" "await act('screen_capture', {}); } finally { }"
# SB3 a second press while picking asks aibd again (red on shot_twice_while_picking)
k apps/web/dist/ws.js '    if (CT.shooting) return; // 選取中再按一次' '    // 選取中再按一次'
# SB4 the button never says it is picking (red on shot_button_not_busy)
k apps/web/dist/ws.js "const btn = CT.shooting ? '<button type=\"button\" class=\"bt tab tshot on\" data-ct=\"shot\"" "const btn = false ? '<button type=\"button\" class=\"bt tab tshot on\" data-ct=\"shot\""
