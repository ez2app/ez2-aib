#!/usr/bin/env bash
# aib-knives: os=any
# DO1–DO14 (Andy 12-09 and 12-10): the cards a person must answer are only inside the 「待決」 tab, which floats up when it is pressed.
# Nothing is drawn between the button row and the input (a persona proposal's result line is the one exception), every screen with an
# input has the tab, a new card only changes the count and flashes it once, and a press that opens another screen closes the list first.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DO1 the cards are drawn above the input again (red on needs_cards_under_the_row)
k apps/web/dist/ws.js "\${esc(P.msg.text)}</div></div>\` : '';" "\${esc(P.msg.text)}</div></div>\` : needCards().map((c) => c.h).join('');"
# DO2 shared, old-mail and item screens have no 待決 tab (red on chat_tools_row_shape)
k apps/web/dist/ws.js "\${needTab()}<span class=\"tabw tabr\"><button type=\"button\" class=\"bt tab tfav" "<span class=\"tabw tabr\"><button type=\"button\" class=\"bt tab tfav"
# DO3 the persona proposal's result line is dropped (red on needs_msg_lost)
k apps/web/dist/ws.js "return P.msg && P.msgAt && (P.ans ||" "return false && P.msgAt && (P.ans ||"
# DO4 answering a card flashes the tab (red on need_flash_on_fewer)
k apps/web/dist/ws.js "if (k.startsWith('need') && n < o.n) o.n = n;" ""
# DO5 changing screen flashes the tab (red on need_flash_on_seat_switch)
k apps/web/dist/ws.js "tabFl(k === 'need' ? k : k + ':'" "tabFl(k + ':'"
# DO6 the list opens downwards (red on need_tab_opens_down)
k apps/web/dist/ws.js "=== 'need' ? 120 : TAB_POP_MIN)" "=== 'need' ? TAB_POP_MIN : TAB_POP_MIN)"
# DO7 the link on a stopped card does nothing in the tab (red on need_tab_limit_link_dead)
k apps/web/dist/ws.js "if (x.closest('.tabpop [data-nalink]'))" "if (x.closest('.needs [data-nalink]'))"
# DO8 the list stays open over the thread it opened (red on need_tab_over_the_opened_thread)
k apps/web/dist/ws.js "if (ao && !x.closest('dialog')) { S.tabPop = null;" "if (ao && !x.closest('dialog')) {"
# DO9 the right column points to the old place (red on needs_pp_points_to_old_place)
k apps/web/dist/ws.js "張:在「待決」裡</div>" "張:在對話輸入框上方</div>"
# DO10 a question a seat asked is drawn a second time as that seat's decision (red on need_ask_drawn_twice)
k apps/web/dist/ws.js " && x.kind !== 'seat.asked');" ");"
# DO11 a redraw while the tab is held down swallows the press (red on tab_press_not_wired)
k apps/web/dist/ws.js "    if (tabHold()) return;" "    if (false) return;"
# DO12 a press whose release never arrives stops the page (red on tab_press_holds_forever)
k apps/web/dist/ws.js "|| Date.now() - TAB_PRESS.at > TAB_PRESS.max) return false;" ") return false;"
# DO13 the top of a long list is cut off by the page's frame (red on tab_pop_cut_by_frame)
k apps/web/dist/ws.js "up = Math.floor(r.top - 14 - lo)," "up = Math.floor(r.top - 14),"
# DO14 the favourites stay open under the 待決 list (red on tab_click_not_wired)
k apps/web/dist/ws.js "if (k === 'need') CT.favOpen = false; S.tabPop =" "S.tabPop ="
