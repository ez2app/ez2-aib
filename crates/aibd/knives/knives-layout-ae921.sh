#!/usr/bin/env bash
# aib-knives: os=unix
# 全頁版面編輯與左右欄收合直條(ae921 11-27)
set -eu
umask 022
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# LY1 laySetCols 縮欄時若把尾欄丟掉而非併入前欄 => lay_shrink_2cols_keeps_all_panels 紅
k 'while (cur.length > n) { const tail = cur.pop(); cur[cur.length - 1].push(...tail); }' 'while (cur.length > n) { cur.pop(); }'
# LY2 layGet 拿掉白名單過濾 => lay_bad_ls_sanitized 紅
k 'const seen = new Set(), slots = o.slots.map((a) => (Array.isArray(a) ? a.filter((x) => LAY_ALL.includes(x) && !seen.has(x) && seen.add(x)) : []));' 'const seen = new Set(), slots = o.slots;'
