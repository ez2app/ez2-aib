#!/usr/bin/env bash
# aib-knives: os=unix
# AP23 網路授權那句四語(fc7f9 11-26,ebab8 02:29 定:6770f a0eb770752 回 net_allow {code, count},頁面出四語;3e53b:只寫「之後的新連線不再放行」)。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, 6770f merge block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# NA1 (中文預覽字)
k '不轉給留下的人格;之後的新連線不再放行`, revoked' '不轉給留下的人格`, revoked'
# NA2 (中文合併後字)
k '`已收回 ${n} 個「一直允許」的網路位址;之後的新連線不再放行`' '`已收回 ${n} 個網路位址`'
# NA3 (中文還原後字)
k '不會恢復;要用請重新允許` },' '不會恢復` },'
# NA4 (英文 revoked)
k 'revoked: (n) => `Took back ${n}' 'revoked: (n) => `Took ${n}'
# NA5 (日文少一個 code)
k 'not_restored: (n) => `取り消した' 'not_restored_: (n) => `取り消した'
# NA6 (韓文少一個 code)
k 'not_restored: (n) => `회수한' 'not_restored_: (n) => `회수한'
# NA7 (count 0 也寫)
k 'Number.isInteger(n) && n > 0 && f ?' 'f ?'
# NA8 (還原後不帶 net)
k 'M.done.net = (r && r.net_allow) || null;' ''
# NA9 (預覽不顯示)
k '${nc}${mgNetHtml(P.net_allow)}${oh ?' '${nc}${oh ?'
# NA10 (讀不到授權清單沒人話)
k '  MG_WHY.net_allow_unreadable = '\''讀不到網路授權清單,這次沒做'\'';' '  MG_WHY.net_allow_unreadable_ = '\'''\'';'
# NA11 (步驟名不翻)
k '${esc(mgOpName(s.op))}' '${esc(String(s.op || '\'''\''))}'
# NA12 (英文步驟名)
k 'en: '\''Take back network permissions'\''' 'en: '\''net_revoke'\'''
