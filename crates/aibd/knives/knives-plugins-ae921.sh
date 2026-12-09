#!/usr/bin/env bash
# aib-knives: os=unix
# 外掛資訊與主機優化頁面(ae921 11-27;DESIGN-plugins-perf-clean §A/§D)
set -eu
umask 022
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PLG1 clean_apply 改送 path 而非只送 ids => opt_apply_payload_shape 紅
k '{ ids: pickedItems.map((it) => String(it.id)) }' '{ paths: pickedItems.map((it) => String(it.path)) }'
# PLG2 fpcOpen clean_apply 拿掉 7 天後才空出 / 可救回字樣 => fpcOpen_clean_apply_missing 紅
k "['注意', '7 天後才空出、可救回', true]" "['注意', '已刪除', true]"
# PLG3 trash_changed 不重掃 => trash_changed_must_refresh_items_and_picks 紅
k "if (rs === 'trash_changed') { await optOpen('clean', O.src);" "if (false) { await optOpen('clean', O.src);"
# PLG4 垃圾桶 0 項仍畫清空鈕 => trash_empty_0_must_not_draw_btn 紅
k "trashN > 0 ? \`<button type=\"button\" class=\"k sm2\" data-opttrash=\"1\"" "true ? \`<button type=\"button\" class=\"k sm2\" data-opttrash=\"1\""
# PLG5 optEmptyTrash 拿掉 trashN <= 0 檢查 => trash_empty_0_must_not_call_fingeract 紅
k "if (!O || O.busy || hasAct('clean_empty') !== true || trashN <= 0) return;" "if (!O || O.busy || hasAct('clean_empty') !== true) return;"
# PLG6 掃描失敗 O.trash==null 誤寫「垃圾桶是空的」=> trash_empty_unknown_must_not_draw_btn 紅
k "const trashMsg = O.trash == null ? '沒掃到，再掃一次' : '垃圾桶是空的';" "const trashMsg = '垃圾桶是空的';"
# FPC1 .fpcbox 改回右上角 => fpcard_bottom_center_missing 紅
kc '.fpcbox{position:fixed;bottom:14px;left:50%;transform:translateX(-50%);width:min(460px,calc(100vw - 28px));' '.fpcbox{position:fixed;top:14px;right:14px;width:min(460px,calc(100vw - 28px));'
# PLGIC1 pluginsHtml 詳情不接 icHtml(card) => plg_itemcard_missing 紅
k 'detHtml = `<div class="plgdet">${icHtml(card)}</div>`;' "detHtml = '';"
# PLGIC2 pluginsHtml 拿掉 ivHtml('ext') 切換鈕 => plg_s11_icon_grid_missing 紅
k "const iv = typeof ivHtml === 'function' ? ivHtml('ext') : '';" "const iv = '';"
# PLGIC3 外掛宮格簡述當 HTML => plg_grid_render_missing 紅
k '`<b class="ict1">${esc(ttl)}</b>`}<span class="ics1">${esc(sm)}</span></button>${btn ? `<span class="icsw">' '`<b class="ict1">${esc(ttl)}</b>`}<span class="ics1">${sm}</span></button>${btn ? `<span class="icsw">'
# THG1 佈景宮格簡述當 HTML => theme_grid_render_missing 紅
k 'aria-expanded="${S.thPick === id}">${ico}${typeof icTtl === '\''function'\'' ? icTtl(ttl, clash, same, id) : `<b class="ict1">${esc(ttl)}</b>`}<span class="ics1">${esc(sm)}</span>' 'aria-expanded="${S.thPick === id}">${ico}${typeof icTtl === '\''function'\'' ? icTtl(ttl, clash, same, id) : `<b class="ict1">${esc(ttl)}</b>`}<span class="ics1">${sm}</span>'
