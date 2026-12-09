#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 管主機席的「回答只留在它自己的視窗」與 @all(ebab8 12-03 17:02,Andy 16:58 system:aibd 紅字):淡色系統提示寫哪一席、舊貼文不猜、@all 不叫醒管主機的夥伴
# k broken turns the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# HK1 host_answer_kept 不走系統提示(又畫成陌生席說話)
k "if (autoOf(p) === HK_AUTO) return hkNote(p);" "if (false) return hkNote(p);"
# HK2 沒給席時猜一個名字
k "\${who || '管主機的夥伴'} 的回答" "\${who || '@' + esc(seatShort({}))} 的回答"
# HK3 @all 照樣叫醒管主機的夥伴
k "if (allH.length) T = T.filter((s) => !allH.includes(s));" "if (false) T = T.filter((s) => !allH.includes(s));"
# HK4 送出處不提示
k "const hkTail = allH.length ? ';' + hkAllW(allH.length) : '';" "const hkTail = '';"
# HK5 全是管主機的也送
k "if (!T.length && allH.length) { say(" "if (false) { say("
# HK6 席名不能點
k "const hkg = x.closest('[data-hkgo]'); if (hkg) {" "const hkg = null; if (hkg) {"
# HK7 不看 aibd 的 host_told
k "sr && Array.isArray(sr.host_told) ? sr.host_told.length :" "false ? 0 :"
# HK8 @all 連明點名的管主機席也拿掉
k "T.filter((s) => srHost(s) && !named.has(s.seat_id))" "T.filter((s) => srHost(s))"
# HK9 沒有鈕也叫人點名字
k "\${who.includes('data-hkgo') ? ',點名字過去看' : ''}" "\${who ? ',點名字過去看' : ''}"
# HK10 拿掉全部管主機席(連明點名的)
k "T = T.filter((s) => !allH.includes(s));" "T = T.filter((s) => !srHost(s));"
[ -z "${KNIFE_MISS}" ]
