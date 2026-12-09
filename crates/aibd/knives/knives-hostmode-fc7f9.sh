#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 host 席的危險程度不能說低;不認得的模式照最高寫(3e53b M1;ebab8 11-29 10:30)
# k broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# HM1 host 沒有名字與等級
k 'host: ['\''管理主機'\'', '\''高'\''], dgrs:' 'dgrs:'
# HM2 host 用低危險的顏色
k 'm === '\''host'\'' || m === '\''site'\'' ? 3 : 4);' 'm === '\''host'\'' || m === '\''site'\'' ? 1 : 4);'
# HM3 不認得的模式當低
k 'm === '\''host'\'' || m === '\''site'\'' ? 3 : 4);' 'm === '\''host'\'' || m === '\''site'\'' ? 3 : m === '\''dgrs'\'' ? 4 : 1);'
# HM4 不認得的模式名字退成 safe
k 'm ? [String(m), '\''最高'\''] : AP_MODE.safe);' 'AP_MODE.safe);'
# HM5 我的夥伴清單又退成 safe
k 'm = x.mode || '\''safe'\'';' 'm = AP_MODE[x.mode] ? x.mode : '\''safe'\'';'
# HM6 對照表把不認得的標在 safe 欄
k 'A.mode ? '\''dgrs'\'' : '\''safe'\''' 'A.mode ? '\''safe'\'' : '\''safe'\'''
# HM7 本人確認卡 host 不標高危險
k 'b.mode !== '\''safe'\'' && b.mode !== '\''work'\'']' 'b.mode === '\''dgrs'\'']'
# HM8 底部摘要退成 safe
k '· ${apModeOf(A.mode)[0]} · ${pn}' '· ${(AP_MODE[A.mode] || AP_MODE.safe)[0]} · ${pn}'

# HM9 host 能力表又寫能讀寫資料夾
k 'const AP_LEVEL = { host: { chat: 1, host: 1,' 'const AP_LEVEL = { host: { chat: 1, own: 1, host: 1,'
# HM10 確認卡的模式名少 host
k 'work: '\''沙盒開發'\'', host: '\''管理主機'\'', site: '\''管理網站'\'', dgrs: '\''完全權限'\'' };' 'work: '\''沙盒開發'\'', site: '\''管理網站'\'', dgrs: '\''完全權限'\'' };'

# HM11 host 網路格採用 capabilities.net
k 'if (k === '\''net'\'' && m === '\''host'\'') return' 'if (false) return'
# HM12 照實那一句沒寫
k '看那台主機自己的網路設定' '那台也連不出去'

# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-hostmode-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-hostmode-fc7f9: 全咬"
