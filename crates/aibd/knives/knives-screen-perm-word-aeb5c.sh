#!/usr/bin/env bash
# aib-knives: os=any
# SW1–SW5 (aeb5c 12-09, r9; 5b560 「螢幕錄製」字與鈕, second wording after afb95): 「打開螢幕錄製設定」 sits next to 📸
# whenever this aibd has screen_permission_open (macOS), not only after a refusal (Andy could not find it to switch the
# permission off). First time: that button → the system asks → tick. Still refused although ticked: reinstall AIB by the
# release page's Install section (12-09 aeb5c M1) — never 「結束 AIB 再打開」, and the page never teaches − / + / a path / ⌘⇧G (afb95: that teaches giving the
# permission to a program swapped in by the same account). Until B the page says AIB does not check the ticked program is its own.
# The name to tick is one function (scrApp): aib-capture since H, whose settings press opens the pane when allowed too.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SW1 (r10, new rule: the settings button sits in the 📸 hover menu only after aibd said the permission is off) a refusal no longer raises it (red on shot_perm_flag_not_kept)
k apps/web/dist/ws.js "aibd_has_screen_permission') CT.permNeed = true;" "aibd_has_screen_permission') CT.permNeed = false;"
# SW2 「結束 AIB 再打開」 comes back (red on restart_word_misleads)
k apps/web/dist/ws.js "再按一次 📸。' + SCR_RISK;" "再按一次 📸。' + SCR_RISK + '(不行就請結束 AIB 再打開)';"
# SW3 already allowed: no word on where to switch it off (red on permopen_allowed_word)
k apps/web/dist/ws.js "' 已經可以錄製螢幕;要關掉,在那一頁取消 ' + scrApp().name + ' 的勾即可'" "' 已經可以錄製螢幕'"
# SW4 the page teaches adding a path with + again (afb95; red on perm_path_taught)
k apps/web/dist/ws.js "' 打勾,再按一次 📸')" "' 打勾,再按一次 📸(找不到就按 + 加回,選檔時按 ⌘⇧G)')"
# SW5 the leftover risk is not said (9ad07 / 5b560; red on perm_risk_unsaid)
k apps/web/dist/ws.js "再按一次 📸。' + SCR_RISK;" "再按一次 📸';"
# SW6 the aibd_has_screen_permission branch says aibd outside its one allowed constant (5b560 DECISION af9bcab0 q2, aeb5c key
# whitelist; red on page_says_aibd)
k apps/web/dist/ws.js "code === 'aibd_has_screen_permission' ? SCR_AIBD_TICKED :" "code === 'aibd_has_screen_permission' ? SCR_AIBD_TICKED + '(aibd)' :"
# SW7 another key's word says aibd (only aibd_has_screen_permission's may; red on page_says_aibd)
k apps/web/dist/ws.js "code === 'capture_unavailable' ? 'AIB 現在沒辦法用 ' + scrApp().name + ' 截圖(它不在、不是" "code === 'capture_unavailable' ? 'aibd 現在沒辦法用 ' + scrApp().name + ' 截圖(它不在、不是"
# SW8 the allowed constant used on another path (aeb5c REVIEW 986d2f71 M1: the exception is bound to the key, so the constant
# appears exactly twice; red on aibd_exception_not_one_key)
k apps/web/dist/ws.js "CT.note = '正在打開「螢幕錄製」設定…';" "CT.note = SCR_AIBD_TICKED;"
# SW9 a second sentence after the allowed definition on the same line (aeb5c REVIEW 986d2f71 M2: the whole line must be one
# plain string; red on page_says_aibd)
k apps/web/dist/ws.js "截圖改由 aib-capture 負責';" "截圖改由 aib-capture 負責'; const ZZ = 'aibd 壞了';"
# SW10 the hint above the crosshair no longer names aib-capture (afb95 REVIEW-PR993 L2; red on shot_hint_names_capture)
k apps/web/dist/ws.js "'Mac 第一次要在系統設定的「螢幕錄製」允許 ' + scrApp().name + '(你自己按)'" "'Mac 第一次要在系統設定允許「螢幕錄製」(你自己按)'"
