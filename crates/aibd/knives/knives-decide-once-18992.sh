#!/usr/bin/env bash
# aib-knives: os=any
# DO1–DO3 (Andy 12-09, r17 screenshot; 5b560): pressing 「待決」 showed the same cards twice, in the floating list and again in the stack
# above the input. While the 待決 list is open the stack draws no cards (the floating list is kept, the lower one dropped); a persona
# proposal's result line still shows there; with another tab open, or none, the stack draws as before.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DO1 the stack draws the cards again while the 待決 list is open (red on needs_drawn_twice_with_tab_open)
k apps/web/dist/ws.js "S.needsFold || S.tabPop === 'need') return msg ?" "S.needsFold || S.tabPop === 'need' && false) return msg ?"
# DO2 any open tab hides the stack, not only 待決 (red on needs_gone_with_other_tab)
k apps/web/dist/ws.js "S.needsFold || S.tabPop === 'need') return msg ?" "S.needsFold || !!S.tabPop) return msg ?"
# DO3 the persona proposal's result line is dropped while the list is open (red on needs_msg_lost_with_tab_open)
k apps/web/dist/ws.js "S.tabPop === 'need') return msg ?" "S.tabPop === 'need') return S.tabPop !== 'need' && msg ?"
