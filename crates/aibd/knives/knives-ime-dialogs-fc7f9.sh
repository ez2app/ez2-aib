#!/usr/bin/env bash
# 打中文提前出英字，第二顆(fc7f9 12-07,9ad07 第 5 點):卡片 / 核准卡視窗組字中不重建、有焦點的框不換;標註框 Enter 走 imeBusy;
# 規則「比對 Enter 沒過 imeBusy 就紅」。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, ime rule block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# ID1 標註框 Enter 改回只看 isComposing / 229
k "      if (e.key === 'Enter' && !imeBusy(e)) { e.preventDefault(); const t = e.target; if (t.value.trim()) { ANN" "      if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) { e.preventDefault(); const t = e.target; if (t.value.trim()) { ANN"
# ID2 核准卡(只看事件那條)組字中照樣重建
k "      if (html !== dlgHtml) { if (imeHold(dlg)) return; fkSet(" "      if (html !== dlgHtml) { fkSet("
# ID3 核准卡改回整塊 innerHTML
k "if (imeHold(dlg)) return; fkSet(dlg, html, fkTake(dlg)); dlgHtml = html; dlg.dataset.id = '';" "if (imeHold(dlg)) return; dlg.innerHTML = html; dlgHtml = html; dlg.dataset.id = '';"
# ID4 卡片視窗組字中照樣重建
k "    if (html !== dlgHtml && imeHold(dlg)) return;" "    if (false) return;"
# ID5 卡片視窗改回整塊 innerHTML(記一筆的框被換掉再 focus)
k "const cKept = fkSet(dlg, html, dlg.dataset.id === n.id ? fkTake(dlg) : null); if (cwF && !cKept) {" "dlg.innerHTML = html; if (cwF) {"
# ID6 回答框的 Enter 拿掉 imeBusy(新的 Enter 處理沒過 imeBusy)
k "    if (e.target.dataset && e.target.dataset.ansfor && e.key === 'Enter' && !imeBusy(e)) { e.preventDefault(); const b = (e.target.closest('.ans') || el)" "    if (e.target.dataset && e.target.dataset.ansfor && e.key === 'Enter') { e.preventDefault(); const b = (e.target.closest('.ans') || el)"
# ID7 換席仍沿用同一個輸入框(兩席草稿相同時 Cmd+Z 叫回上一席的字;aeb5c L2)
k "    const fkF = fkMode === S.mode ? fkTake(el) : null; fkMode = S.mode;" "    const fkF = fkTake(el); fkMode = S.mode;"
# ID8 換卡仍沿用卡片視窗裡的框
k "dlg.dataset.id === n.id ? fkTake(dlg) : null" "fkTake(dlg)"
