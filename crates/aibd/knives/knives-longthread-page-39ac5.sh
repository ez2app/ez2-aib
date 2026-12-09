#!/usr/bin/env bash
# aib-knives: os=unix
# 長對話(39ac5 12-07;9ad07 派,RCPT-longthread-39ac5-1207):席的對話窗只畫最近 TL_CAP(200)列,捲到頂或按「再往前」再補;
# 往上看時新訊息進來,開頭那一列不動;重畫後貼底不先讀 scrollHeight;時間格式記住算過的。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, tlcap_* / tlmore_* / tparts_memo) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# L1 不設上限(整串都畫)
kf ws.js '    let from = Math.max(0, hs.length - TL_CAP);' '    let from = 0;'
# L2 往上看時新的進來,開頭被擠走
kf ws.js '    if ((!atEnd || st.hold) && st.pin != null && st.pin < from) from = st.pin;' ''
# L3 「再往前」沒多補
kf ws.js 'if (st.pin != null) { st.pin = Math.max(0, st.pin - TL_CAP); st.hold = true; }' ''
# L4 席窗沒用上限
kf ws.js "tlCap('seat:' + s.seat_id, seatFold(rows, 'seat:' + s.seat_id))" "seatFold(rows, 'seat:' + s.seat_id).map((h) => (typeof h === 'function' ? h() : h)).join('')"
# L5 換窗不回到最近 200 列
kf ws.js 'function setMode(m) { S.tlWin = {}; S.tlFree = false;' 'function setMode(m) { S.tlFree = false;'
# L6 「再往前」按了沒反應
kf ws.js "    const tm = x.closest('[data-tlmore]'); if (tm) return tlMore(tm.dataset.tlmore);" ''
# L7 捲到頂不補
kf ws.js "t.id !== 'tl' || t.scrollTop > 40 ||" "t.id !== 'tl' || true ||"
# L8 重畫後又讀 scrollHeight(逼同步排版)
kf ws.js '!keepScroll || keepScroll.atEnd ? 1e9 : keepScroll.top;' '!keepScroll || keepScroll.atEnd ? t.scrollHeight : keepScroll.top;'
# L9 時間格式不記(每次重算)
kf ws.js '    if (k === k) { const c = TP_MEMO.get(k); if (c) return c;' '    if (k === k) { const c = null; if (c) return c;'
# L10 貼底時按「看更早」沒補(下一次重畫當成貼底又縮回去)
kf ws.js '(!atEnd || st.hold) && st.pin' '!atEnd && st.pin'
# L11 「看更早」的 hold 不放掉(回到底部不縮回 200 列;aeb5c REVIEW-longthread-b4da5a0ee8 M1)
kf ws.js '    st.hold = false;' ''
# L12 時間記憶沒有上限(頁面開久了一直長;aeb5c L1)
kf ws.js ' if (TP_MEMO.size > 5000) TP_MEMO.clear();' ''
