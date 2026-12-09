#!/usr/bin/env bash
# aib-knives: os=any
# SW1–SW5 (aeb5c 12-09, r9; 5b560 「螢幕錄製」字與鈕, second wording after afb95): 「打開螢幕錄製設定」 sits next to 📸
# whenever this aibd has screen_permission_open (macOS), not only after a refusal (Andy could not find it to switch the
# permission off). First time: that button → the system asks → tick. Still refused although ticked: reinstall AIB with an
# update sheet — never 「結束 AIB 再打開」, and the page never teaches − / + / a path / ⌘⇧G (afb95: that teaches giving the
# permission to a program swapped in by the same account). Until B the page says AIB does not check the ticked program is its own.
# The name to tick is one function (scrApp): aib-capture since H, whose settings press opens the pane when allowed too.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SW1 the settings button only after a refusal again (red on perm_button_not_always)
k apps/web/dist/ws.js "\${ctHas('screen_permission_open') ? \`<button type=\"button\" class=\"ctb ctperm\"" "\${CT.perm && ctHas('screen_permission_open') ? \`<button type=\"button\" class=\"ctb ctperm\""
# SW2 「結束 AIB 再打開」 comes back (red on restart_word_misleads)
k apps/web/dist/ws.js "再按一次 📸。' + SCR_RISK;" "再按一次 📸。' + SCR_RISK + '(不行就請結束 AIB 再打開)';"
# SW3 already allowed: no word on where to switch it off (red on permopen_allowed_word)
k apps/web/dist/ws.js "' 已經可以錄製螢幕;要關掉,在那一頁取消 ' + scrApp().name + ' 的勾即可'" "' 已經可以錄製螢幕'"
# SW4 the page teaches adding a path with + again (afb95; red on perm_path_taught)
k apps/web/dist/ws.js "' 打勾,再按一次 📸')" "' 打勾,再按一次 📸(找不到就按 + 加回,選檔時按 ⌘⇧G)')"
# SW5 the leftover risk is not said (9ad07 / 5b560; red on perm_risk_unsaid)
k apps/web/dist/ws.js "再按一次 📸。' + SCR_RISK;" "再按一次 📸';"
# SW6 the one line allowed to say aibd (5b560 12-09) says more than the list's name (red on aibd_exception_not_one_line / page_says_aibd)
k apps/web/dist/ws.js "(只拿掉 aibd,不要動 aib-capture)" "(只拿掉 aibd,aibd 會自己重開)"
