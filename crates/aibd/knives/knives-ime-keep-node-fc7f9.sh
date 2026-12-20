#!/usr/bin/env bash
# aib-knives: os=macos   # knife-baseline on ubuntu: the_page_is_checked_without_a_browser is red with no knife in (rc 101; cause not found yet; run 48283183967)
# 打中文提前出英字(fc7f9 12-07,9ad07 急件;Andy:Firefox + 嘸蝦米打快就出英字，放慢才正常):render 時有焦點的輸入框沿用原節點，
# 不換、不重新 focus、不設選取範圍;對不上就退回整塊換。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, fk block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# FK1 render 改回整塊 innerHTML(有焦點的框每次重畫都被換掉)
k '    const fkKept = fkSet(el, pgHtml, fkF, fkT)' '    const fkKept = ((r, h) => { r.innerHTML = h; return false; })(el, pgHtml)'
# FK2 留住了仍跑 7 處還焦點(重新 focus + 設選取範圍,Firefox 會把組字的字母上字)
k '    if (!fkKept) { // 節點留著' '    if (true) { // 節點留著'
# FK3 祖先那層把框也拿掉再放回(框離開頁面一次，焦點與組字都斷)
k 'for (const c of [...op.childNodes]) if (!map.has(c) && !same.has(c) && !fo.has(c)) c.remove();' 'for (const c of [...op.childNodes]) if (map.has(c)) { c.remove(); op.appendChild(c); } else if (!same.has(c) && !fo.has(c)) c.remove();'
# FK4 鍵不算 data-*(兩個回答框分不出來，留錯框)
k "if (at.name.slice(0, 5) === 'data-') a.push" "if (false) a.push"
# FK5 同鍵兩個仍硬留第一個
k 'pn = hits.length === 1 ? up(hits[0], tmp) : null;' 'pn = hits.length >= 1 ? up(hits[0], tmp) : null;'
# FK6 祖先層數 / 標籤對不上仍硬留
k "if (!pn || pn.length !== po.length || pn.some((n, i) => n.tagName !== po[i].tagName) || " "if (!pn || "
# FK7 框的屬性不抄新的(提示字、disabled 停在舊的)
k "    for (const at of [...n.attributes]) if (!(isBox && at.name === 'value')" "    for (const at of [...n.attributes]) if (!isBox && !(isBox && at.name === 'value')"
# FK8 留下的祖先不套 data-sty(版面停在舊的)
k "    if (o.hasAttribute('data-sty')) applySty(o);" "    void applySty;"
# FK9 勾選框也留(勾選狀態蓋掉新畫面的)
k "const FK_TYPES = /^(checkbox|radio|" "const FK_TYPES = /^(radio|"
# FK10 框已不在頁面仍照留(拿到的是舊樹裡的節點;跟捲動節點一起時,整塊換掉、捲動節點也沒留住)
k '.filter((k) => k && k.x.isConnected && root.contains(k.x))' '.filter((k) => k)'
# FK11 程式改了框裡該放的字仍硬留(送出後字不清、按 @ 插不進名字)
k ' || (k === F && hits[0].value !== F.x.value)) continue;' ') continue;'
# (FK12 不設:「兩條路對到不同的新節點」那一道拿掉後,那一層的新節點序列會出現同一個舊節點兩次,下一道「留下的順序變了」(FK14)一定擋下、一樣整塊換;
#  兩道擋的是同一件事,拿掉其一結果不變。測試 fk_two_paths_split_rebuilds 照留。39ac5 12-08)
# FK13 留下的節點裡面還有另一個要留的仍照留(001c4 12-15 重錨:4246baf410 整塊換時也清 root.__kids)
k "    for (const [o] of leaf) if (plans.some((P) => P.po.indexOf(o) >= 0 && P.po.indexOf(o) < P.po.length - 1)) { root.innerHTML = html; root.__kids = null; return false; }" "    void leaf;"
# FK14 留下的順序變了仍照留(要搬節點)(001c4 12-15 重錨:4246baf410 把這道檢查改成比「路上的節點」pathNow / pathNew;紅在 fk_order_changed_rebuilds)
k "      if (pathNow.length !== pathNew.length || pathNow.some((c, i) => c !== pathNew[i])) return false;" "      void pathNew;"
# FK15 捲動節點沒對上也說留住了(render 不寫回位置,搬了位置的對話框停在最上面)
k "    fkSet.t = plans.some((P) => P.k === T);" "    fkSet.t = !!T;"
