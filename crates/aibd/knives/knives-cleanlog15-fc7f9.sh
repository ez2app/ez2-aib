#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 15 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
# ebab8 / 90856 n=55 a1c:一把不咬不再停在那裡(set -e 讓後面 81 把沒跑)⇒ 每把都跑、最後彙總;有任何一把不咬 ⇒ 整檔 rc 1(判紅照舊)
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
ki() { python3 -I scripts/knife.py apps/web/dist/index.html "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS index.html: $1" >&2; }; }
# RP14 只認 reason、不認 code 那一欄
k '[e.reason, e.code, e.body && e.body.reason, e.body && e.body.code,' '[e.reason, e.body && e.body.reason,'
# RP11 接住了但不出橫幅
k '{ if (typeof S !== '\''undefined'\'') S.pairCarried = true; return rpW('\''carried'\''); }' '{ return rpW('\''carried'\''); }'
# RP12 橫幅沒有重新配對鈕
k '${esc(rpW('\''carried'\''))}<button type="button" class="k g" data-repair="1">${esc(rpW('\''again'\''))}</button></div>` : '\'''\''}${rpCode()' '${esc(rpW('\''carried'\''))}</div>` : '\'''\''}${rpCode()'
# 配對畫面不出現終端機(Andy 11-29 08:39 / 08:50)
# NT1 Linux 也被當成 Mac 寫 Spotlight
k 'return o ? /^(mac|darwin)/.test(o) : /Mac/.test(' 'return o ? true : /Mac/.test('
# NT2 拿碼那句又叫人去終端機
k 'const PAIR_GET = '\''打開 AIB,它會打開這一頁' 'const PAIR_GET = '\''在終端機打開 AIB,它會打開這一頁'
# NT3 頁面還沒讀到確認方式時又寫到終端機確認
k 'return pairL(pairWaitSay(P.chan, P.kk)(`<div class="pairbox">${PAIR_WAIT_MAC}${P.short' 'return pairL(pairWaitSay(P.chan, P.kk)(`<div class="pairbox">${PAIR_WAIT_TERM}${P.short'
# NT4 勾選框又寫終端機
k '> 在這一頁確認就好</label>' '> 在這一頁確認,終端機不用按 y</label>'
# NT5 過期那句又寫指令
k 'return pairL(pairSay('\''這組碼過期了,'\'' + PAIR_AGAIN));' 'return pairL(pairSay('\''這組碼過期了,請再打一次 aibd ctl web'\''));'
# NT6 碼打錯那句又寫終端機
k 'r.status === 401) ? '\''碼打錯了,對一下 AIB 給的碼再送'\''' 'r.status === 401) ? '\''碼打錯了,對一下終端機上的碼再送'\'''
# NT7 Windows 拿碼句沒換成開始選單
k '[PAIR_GET, '\''從開始選單或桌面點「AIB」,它會打開這一頁並給你配對碼,把碼打在這裡。'\''],' '[PAIR_GET, PAIR_GET],'
# PGGT1(Andy 11-29 14:32:指引鈕要切到主機分頁)
k '    S.ftab = '\''host'\''; try { localStorage.setItem('\''aib.ws.ftab'\'', '\''host'\''); }' '    try { localStorage.setItem('\''aib.ws.ftab'\'', '\''host'\''); }'
# PGGT2(Andy 11-29 14:32:指引鈕要切到主機分頁)
k 'localStorage.setItem('\''aib.ws.ftab'\'', '\''host'\''); } catch (e)' 'localStorage.setItem('\''aib.ws.ftab'\'', S.hs.at); } catch (e)'
# PGGT3(Andy 11-29 14:32:指引鈕要切到主機分頁)
k 'if (i.scrollIntoView) i.scrollIntoView({ block: '\''center'\'' });' ''
# PGGT4(加 / 拿掉主機後指引重讀)
k ''\''host_add'\'', '\''managed_host_add'\'', '\''managed_host_remove'\'',' ''\''host_add'\'','
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog15-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog15-fc7f9: 全咬"
