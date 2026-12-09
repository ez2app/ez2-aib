#!/usr/bin/env bash
# aib-knives: os=unix
# AI 登入用量卡 + 節省時間設定(ebab8 11-27;Andy 20:2x「用方格呈現用量、重綁可預設瀏覽器」、21:0x「設定放看板左邊」、21:3x「每個 AI 自己的瀏覽器、全部收合預設收合、整齊一致」;f163c REVIEW-evdq-3792bd21 N1)
# k broken turns the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# AC1 每家共用一個瀏覽器鍵
k "const v = localStorage.getItem('aib.ws.rlBrowser.' + k) || old;" "const v = old;"
# AC2 舊的共用鍵不再接過來
k "const old = localStorage.getItem('aib.ws.rlBrowser') || '';" "const old = '';"
# AC3 預設攤開
k "const open = S.acuOpen[k] === true;" "const open = S.acuOpen[k] !== false;"
# AC4 沒寫重置時間的 100% 不算滿
k "r.used_pct >= 100 && !(r.resets_at && r.resets_at <= nowS) &&" "r.used_pct >= 100 && r.resets_at > nowS &&"
# AC5 過期不變灰
k "const old = !r.observed_at || nowS - Date.parse(r.observed_at) / 1000 > 6 * 3600;" "const old = false;"
# AC6 重綁鈕文字又換到提示字
k 'relogHtml(k, true).replace('\''>登入 '\'' + RELOG_NAME[k] + '\''</button>'\'', '\''>重綁</button>'\'')' 'relogHtml(k, true).replace('\''登入 '\'' + RELOG_NAME[k], '\''重綁'\'')'
# AC7 設定鈕不見
k 'data-tsset="1" aria-expanded' 'data-tsgone="1" aria-expanded'
