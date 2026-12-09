#!/usr/bin/env bash
# aib-knives: os=unix
# 重畫不跳回(fc7f9 12-07,ebab8 9ad07 急件;Andy 13:1x「我向下拉，畫面會一直向上跳回」):render 整頁重建後，區內捲軸還原、
# 還焦點不捲整頁、ws.css 每個會捲動的區都登記。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, scroll-keep block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SK1 render 不還原區內捲軸
k '    queueMicrotask(() => scRestore(el, scK)); // fc7f9 12-07' '    // knife'
# SK2 還原時沒把位置寫回
k 'if (x && !x.scrollTop && !x.scrollLeft) { x.scrollTop = t; x.scrollLeft = l; } }' 'if (x && !x.scrollTop && !x.scrollLeft) { void t; void l; } }'
# SK3 還焦點會捲整頁(拿掉 preventScroll)
k 'try { x.focus({ preventScroll: true }); } catch (e) { x.focus(); }' 'x.focus();'
# SK4 會捲動的區沒登記(搜尋結果 .srw)
k "'.treebox', '.srw'," "'.treebox',"
# SK5 render 還焦點又用會捲整頁的 focus()
k "if (focus) { const i = document.getElementById('inp'); if (i) { focusStay(i);" "if (focus) { const i = document.getElementById('inp'); if (i) { i.focus();"
# SK6 指引只記最後一個目標(來回換就每次都捲)
k '!(S.gScr && S.gScr[R.key])) { (S.gScr = S.gScr || {})[R.key] = 1;' 'S.gScr !== R.sel) { S.gScr = R.sel;'
# SK7 同一類區個數變了仍寫回(套到別的區)
k 'if (xs.length !== n) continue; ' ''
# SK8 還原蓋掉重畫後別處剛設的位置(送出後捲到最新)
k 'if (x && !x.scrollTop && !x.scrollLeft) { x.scrollTop' 'if (x) { x.scrollTop'
# SK9 還原改回 render 當下(整頁會被夾掉約 40px;測試認的是接線)
k '    queueMicrotask(() => scRestore(el, scK)); // fc7f9 12-07' '    scRestore(el, scK); // fc7f9 12-07'
# SK10 鍵只用目標、不分步驟(共用的鈕換到下一步時不再捲;aeb5c M1)
k "    return { sel, key: na + '|' + sel, to," "    return { sel, key: sel, to,"
