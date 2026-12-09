#!/usr/bin/env bash
# aib-knives: os=any
# SW1–SW5 (aeb5c 12-09, r9; 5b560 「螢幕錄製」字與鈕): 「打開螢幕錄製設定」 sits next to 📸 whenever this aibd has
# screen_permission_open (macOS), not only after a refusal (Andy could not find it to switch the permission off); still refused
# after the settings: the entry already ticked is removed with − and added back with + (the signature changed with the update),
# never 「結束 AIB 再打開」; already allowed: where to switch it off (aibd opens no pane then). The name / path to tick is one
# function (scrApp) so 18992's H can change it to aib-capture in one line.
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
k apps/web/dist/ws.js "' 已經可以錄製螢幕。要關掉:系統設定 → 隱私權與安全性 → 螢幕錄製,取消 ' + scrApp().name + ' 的勾'" "' 已經可以錄製螢幕'"
# SW4 the path to add back is not where aib-capture sits (next to aibd) (red on restart_word)
k apps/web/dist/ws.js "path: '~/.ez2-aib/bin/aib-capture' };" "path: '/Applications/AIB.app' };"
# SW5 the + file window hides .ez2-aib and nothing says how to reach it (9ad07 #990 L1; red on perm_hidden_folder_no_way)
k apps/web/dist/ws.js "(選檔視窗預設看不到點開頭的資料夾:按 ⌘⇧G,貼上 ' + scrApp().path + ' 再按「打開」)" ""
