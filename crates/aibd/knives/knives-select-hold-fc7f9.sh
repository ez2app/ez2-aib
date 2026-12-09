#!/usr/bin/env bash
# aib-knives: os=unix
# 對話區選字不被重畫打斷(fc7f9 12-07,Andy「我選擇對話中的幾個字,但他無法選正確,會選一大片」,Firefox;9ad07 派):
# 拖選中、對話區(#tl)剛選好字時 render 不重畫;放開且選取收掉、點到別處、或放著超過 SEL_MAX 才補畫。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, SEL block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SH1 render 不看選取(拖選中照樣重畫,Firefox 從頁首選到滑鼠)
k "    if (selHold()) return; // fc7f9 12-07" "    if (false) return; // fc7f9 12-07"
# SH2 只擋拖選中,放開後選好的字被重畫洗掉
k "if (!SEL.down && !(has && Date.now() - SEL.at <= SEL_MAX)) return false;" "if (!SEL.down) return false;"
# SH3 選取收掉後不補畫(畫面停在舊的)
k "if (SEL.held && !selHold()) { SEL.held = false; setTimeout(redraw, 0); }" "if (SEL.held && !selHold()) { SEL.held = false; }"
# SH4 按在對話區的鈕上也當成選字(按鈕後畫面停住)
k "t.closest('button,a,input,textarea,select,label,summary,[data-copy],[contenteditable]')" "t.closest('input,textarea')"
# SH5 選好字放著永遠不重畫
k "const SEL_MAX = 30000;" "const SEL_MAX = Infinity;"
# SH6 點到對話區外不放開(選字後點輸入框,畫面還停著)
k "SEL.down = SEL.inTl; SEL.at = Date.now(); free();" "SEL.down = SEL.inTl || SEL.down; SEL.at = Date.now();"
# SH7 沒接到 document 上
k "  selWire(document, render);" "  // selWire(document, render);"
# SH8 拖選中沒有上限(收不到放開時畫面一直停,aeb5c L1)
k "    if (SEL.down && Date.now() - SEL.at > SEL_MAX) SEL.down = false; // L1" "    if (false) SEL.down = false; // L1"
# SH9 pointercancel 沒接(拖放開始後畫面停住,aeb5c L1)
k "    root.addEventListener('pointercancel', up, true);" "    // root.addEventListener('pointercancel', up, true);"
# SH10 放著不動的選取沒有定時檢查(到 SEL_MAX 也不補畫,aeb5c L3)
k "    setInterval(free, 5000); // 放著不動的選取到 SEL_MAX 補畫" "    // setInterval(free, 5000); // 放著不動的選取到 SEL_MAX 補畫"
# SH11 在輸入框按鍵不放開(Tab 進去打字送出,畫面停著,aeb5c L2)
k "if (t && t.nodeType === 1 && t.closest && t.closest('input,textarea,select,[contenteditable]')) { SEL.inTl = false; SEL.down = false; free(); }" "if (false) { SEL.inTl = false; SEL.down = false; free(); }"
# SH12 對話區外的選取變動也把時間往後推(aeb5c L2)
k "if (s && s.rangeCount && selTl(s.anchorNode) && selTl(s.focusNode)) SEL.at = Date.now();" "SEL.at = Date.now();"
