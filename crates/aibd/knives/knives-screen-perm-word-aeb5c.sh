#!/usr/bin/env bash
# aib-knives: os=any
# SW1–SW5 (aeb5c 12-09, r9; 5b560 「螢幕錄製」字與鈕; 5b560 #991 定案 before B): 「打開螢幕錄製設定」 sits next to 📸 whenever
# this aibd has screen_permission_open (macOS), not only after a refusal (Andy could not find it to switch the permission off);
# still refused after the settings: reinstall with the swap sheet, never 「結束 AIB 再打開」 and never a + / path / ⌘⇧G how-to
# (before B, AIB does not check that aib-capture is its own: teaching to add it back would teach ticking a swapped one), and the
# first-time word says so; already allowed: the pane is open, switch it off there. The name to tick is one function (scrApp).
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SW1 the settings button only after a refusal again (red on perm_button_not_always)
k apps/web/dist/ws.js "\${ctHas('screen_permission_open') ? \`<button type=\"button\" class=\"ctb ctperm\"" "\${CT.perm && ctHas('screen_permission_open') ? \`<button type=\"button\" class=\"ctb ctperm\""
# SW2 「結束 AIB 再打開」 comes back (red on restart_word_misleads)
k apps/web/dist/ws.js "' 打勾,再按一次 📸';" "' 打勾,再按一次 📸(不行就請結束 AIB 再打開)';"
# SW3 already allowed: no word on where to switch it off (red on permopen_allowed_word)
k apps/web/dist/ws.js "' 已經可以錄製螢幕;要關掉,在那一頁取消 ' + scrApp().name + ' 的勾即可'" "' 已經可以錄製螢幕'"
# SW4 still refused: the + how-to comes back instead of the reinstall (red on restart_word)
k apps/web/dist/ws.js "' 已經打勾還是不行,請用換版單重裝 AIB,再按 📸'" "' 已經打勾還是不行,請按 − 移除再按 + 加回,再按 📸'"
# SW5 the first-time word no longer says AIB does not check aib-capture yet (afb95 #991 M2; red on capture_identity_unsaid)
k apps/web/dist/ws.js "(這一版 AIB 還不會核對清單裡的 ' + scrApp().name + ' 是不是自己那一支:只勾你按了設定鈕、系統跳出詢問後出現的那一筆)" ""
