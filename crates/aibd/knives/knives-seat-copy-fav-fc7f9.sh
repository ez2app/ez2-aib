#!/usr/bin/env bash
# 跟席對話窗的複製與 ☆(fc7f9 12-07,Andy 14:2x「對話框原有的複製對話、加入最愛都不見了」;9ad07 定修法):
# 席的輸出每段文字、你說的整段，都有複製與 ☆;key = o:<session>:<事件序號>[:第幾段] / o:<session>:said:<時刻>。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, seat copy block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# CF1 席的輸出沒有複製與 ☆
k "<span class=\"oact\">\${copyBtn(ok, c.text)}\${favBtn(ok, c.text, 'seat:' + seatId, it.occurred_at, { seat_id: seatId })}</span>" "<span class=\"oact\"></span>"
# CF2 你說的只複製畫出來的第一行
k "<span class=\"oact\">\${copyBtn(ok, m.text)}" "<span class=\"oact\">\${copyBtn(ok, m.text.split('\\n')[0])}"
# CF3 一個事件裡兩段文字用同一個 key(第二段的複製拿到第一段)
k "(tn++ ? ':' + tn : '')" "(tn++ ? '' : '')"
# CF4 key 不帶事件序號(重畫後每段都同一個 key)
k "(it.sequence != null ? it.sequence : it.occurred_at)" "''"
