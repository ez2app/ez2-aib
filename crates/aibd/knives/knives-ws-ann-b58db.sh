#!/usr/bin/env bash
# aib-knives: os=any
# r45 截圖標註窗(b58db 12-17,9ad07 DESIGN-shot-editor §1 / §3):刀照目標檔分，只錨 ws.js 標註窗那幾處與 r40-i18n 工具名
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# AN1 拖曳預覽又一律方框(r45_ann_preview_shape)
k ws.js "    if (ANN.crop && ANN.tool !== 'crop') { const p =" "    if (false) { const p ="
# AN2 裁切工具也畫成形狀，沒有虛線框(反方向;r45_ann_preview_shape)
k ws.js "    if (ANN.crop && ANN.tool !== 'crop') { const p =" "    if (ANN.crop) { const p ="
# AN3 一進來沒有整張選好(r45_ann_crop_tool)
k ws.js "    annCrop({ x: 0, y: 0, w: img.naturalWidth || img.width, h: img.naturalHeight || img.height });" "    void 0;"
# AN4 裁切工具沒把已畫的跟著搬(r45_ann_crop_tool)
k ws.js "o.r = { x: o.r.x - r.x, y: o.r.y - r.y, w: o.r.w, h: o.r.h };" "o.r = o.r;"
# AN5 工具列沒有 ✂ 裁切(r45_ann_crop_tool)
k ws.js "['text', 'T 文字'], ['crop', '✂ 裁切']];" "['text', 'T 文字']];"
# AN6 工具名不在翻譯表(r45_ann_lang)
k r40/r40-i18n.js "    '✂ 裁切': [" "    '✂ 剪裁': ["
# AN7 號碼不會自動加一(r45_ann_num)
k ws.js "n: ANN.ops.filter((o) => o.t === 'num').length + 1 }); ANN.sel = ANN.ops.length - 1;" "n: 1 }); ANN.sel = ANN.ops.length - 1;"
# AN8 號碼畫成方框(r45_ann_num)
k ws.js "    else if (o.t === 'num') {" "    else if (o.t === 'num_x') {"
# AN9 字母快捷鍵不換工具(r45_ann_keys)
k ws.js "if (ANN.crop && ANN_KEYS[kk]) {" "if (false) {"
# AN10 附一句話那格打字也被攔(反方向;r45_ann_keys)
k ws.js "(e.target.matches && e.target.matches('input,textarea,select'))) return;" "false) return;"
# AN11 Shift 不鎖正方 / 45°(r45_ann_shift)
k ws.js "const m = Math.max(Math.abs(dx), Math.abs(dy)); return" "const m = Math.abs(dx); return"
# AN12 工具列沒浮在圖上(r45_ann_float)
k ws.js "T.classList.add('annfloat'); C.append(T); annBarDrag(T, C);" "T.classList.add('annfloat'); annBarDrag(T, C);"
# AN13 裁切後馬賽克的取樣沒跟著換座標(會露出別處的原圖;afb95 REVIEW-r45-shot-ann N1;先紅 r45_ann_crop_tool,r45_ann_mosaic_after_crop 也守)
k ws.js "for (const q of [o.a, o.b]) if (q) { q.x -= r.x; q.y -= r.y; } o.r = { x: o.r.x - r.x, y: o.r.y - r.y, w: o.r.w, h: o.r.h };" "for (const q of [o.a, o.b]) if (q) { q.x -= r.x; q.y -= r.y; }"
# AN14 馬賽克放大時平滑(格子糊掉、接近原圖;r45_ann_mosaic_after_crop)
k ws.js "x.imageSmoothingEnabled = false; x.drawImage(sc, 0, 0, sw, sh, r.x, r.y, r.w, r.h);" "x.drawImage(sc, 0, 0, sw, sh, r.x, r.y, r.w, r.h);"
# AN15 焦點在取消 / 複製上按 Enter 也送出(9ad07;r45_ann_keys)
k ws.js "if (e.key === 'Enter' && ANN.crop && !imeBusy(e) && (!onBtn || toolBtn)) {" "if (e.key === 'Enter' && ANN.crop && !imeBusy(e)) {"
# AN16 焦點在工具鈕上按 Enter 不送(反方向;r45_ann_keys)
k ws.js "toolBtn = onBtn && onBtn.matches('[data-anntool],[data-anncol]');" "toolBtn = false;"
# AN17 截完不跳選單(先紅 r45_shot_design_cleared,r45_shot_pick_hooked 也守)
k ws.js "CT.note = ''; CT.shotPick = CT.att[CT.att.length - 1]; CT.shotDesign = false; render(); // §2" "CT.note = ''; render(); // §2"
# AN18 沒有存檔的路也放「進入設計」(按了沒反應;先紅 branch_only_act_not_gated,r45_shot_pick 也守)
k ws.js "const design = ctHas('design_put') ?" "const design = true ?"
# AN19 拿掉沒拿掉那一張(r45_shot_pick)
k ws.js "if (m === 'drop') { CT.att.splice(k, 1); return render(); }" "if (m === 'drop') { return render(); }"
# AN20 標註後送沒開那一張的標註窗(先紅 r45_shot_back_after_ann,r45_shot_pick 也守)
k ws.js "im.onload = () => { annBuild(im, true, k); ANN.pickBack = true; }; im.src = a.full || a.thumb; return render(); }" "return render(); }"
# AN21 點空心框裡面也當成按在線上(會誤搬;§6;r45_ann_select_move)
k ws.js "if (t && (t.edge || t.i === ANN.sel)) { ANN.sel = t.i; annSnap();" "if (t) { ANN.sel = t.i; annSnap();"
# AN22 ⌥ 拖還是去選 / 搬(要一定畫新的;§6;r45_ann_select_move)
k ws.js "const t = e.altKey ? null : annPick(ANN.ops, p, tol, annMeasure);" "const t = annPick(ANN.ops, p, tol, annMeasure);"
# AN23 搬了不能 ⌘Z(沒先存一份;§6;r45_ann_select_move)
k ws.js "ANN.sel = t.i; annSnap(); ANN.grab = { k: 'mv', p, moved: false," "ANN.sel = t.i; ANN.grab = { k: 'mv', p, moved: false,"
# AN24 工具列拖不動(r45_ann_bar_drag)
k ws.js "T.addEventListener('pointermove', (e) => { if (!g) return;" "T.addEventListener('pointermove', (e) => { if (true) return;"
# AN25 拖到按鈕上也當成拖工具列(按鈕按不到;r45_ann_bar_drag)
k ws.js "if (e.target.closest('button,input,select')) return; const b = T.getBoundingClientRect()" "const b = T.getBoundingClientRect()"
# AN26 進入設計不先講「所有 AI 都讀得到」就存(afb95 L1;先紅 branch_only_act_not_gated,r45_shot_design 也守)
k ws.js "if (m === 'design' && a && ctHas('design_put')) { CT.shotDesign = true; return render(); }" "if (m === 'design' && a && ctHas('design_put')) m = 'designok';"
# AN27 送 design_put 帶的不是上傳的 media_id(r45_shot_design)
k ws.js "act('design_put', { media_id: String(a.id) })" "act('design_put', { media_id: String(a.full) })"
# AN28 標註完沒回到選單(蓋好的那張存不進設計;9ad07 讀碼 1;r45_shot_back_after_ann)
k ws.js "        if (ANN.pickBack) { CT.shotPick = item; CT.shotDesign = false; }" "        if (false) { CT.shotPick = item; CT.shotDesign = false; }"
# AN29 縮圖上的 ✎ 標註完也跳選單(反方向;r45_shot_back_only_from_pick)
k ws.js "        if (ANN.pickBack) { CT.shotPick = item;" "        if (true) { CT.shotPick = item;"
# AN30 選單又用序號認圖(前面那張拿掉就指錯;9ad07 讀碼 3;先紅 r45_shot_design,r45_shot_ref_not_index 也守)
k ws.js "const shotAtt = () => (CT.shotPick && CT.att.includes(CT.shotPick) ? CT.shotPick : null);" "const shotAtt = () => (CT.shotPick ? CT.att[1] || null : null);"
# AN31 送出時沒清「存成設計稿?」(下一張直接跳到確定存;9ad07 讀碼 2;r45_shot_design_cleared)
k ws.js "if (media.length) { CT.shotPick = null; CT.shotDesign = false; CT.att =" "if (media.length) { CT.shotPick = null; CT.att ="
# AN32 拿掉附件時沒清(r45_shot_design_cleared)
k ws.js "if (!shotAtt()) { CT.shotPick = null; CT.shotDesign = false; } return render(); }" "CT.shotPick = null; return render(); }"
# AN33 拖完沒存 aibd(換頁就忘;r45_ann_bar_saved)
k ws.js "T.addEventListener('pointerup', () => { if (g) annBarSave(); g = null; });" "T.addEventListener('pointerup', () => { g = null; });"
# AN34 開窗沒讀回上次的位置(r45_ann_bar_saved)
k ws.js "annBarLoad().then(() => { if (ANN_BAR && T.isConnected !== false) put(ANN_BAR); });" ""
# AN35 舊 aibd(讀不到 annbar)也去存(反方向;r45_ann_bar_drag)
k ws.js "    if (ANN_BAR_REV == null || !ANN_BAR) return;" "    if (!ANN_BAR) return;"
# AN36 疊在一起時沒選最上面那個(r45_ann_pick)
k ws.js "    for (let i = ops.length - 1; i >= 0; i--) {" "    for (let i = 0; i < ops.length; i++) {"
# AN37 觸控點選範圍沒放大(r45_ann_pick 的觸控那格由 annTol 給;r45_ann_touch)
k ws.js "((e && e.pointerType === 'touch' ? 22 : 10) / (ANN.k || 1))" "(10 / (ANN.k || 1))"
# AN38 拖白點不改大小(r45_ann_resize)
k ws.js "    o.a = { x: fx, y: fy }; o.b = { x: p.x, y: p.y }; annFitR(o);" "    void fx; void fy;"
# AN39 號碼工具點在已有的東西上又放一個新號碼(r45_ann_resize)
k ws.js "    if (!moved && D.in != null) { ANN.sel = D.in; annDraw(); return annPop(); }" ""
# AN40 編輯列換色不能 ⌘Z(r45_ann_pop)
k ws.js "if (b) { annSnap(); o.col = b.dataset.annpc; return done(); }" "if (b) { o.col = b.dataset.annpc; return done(); }"
# AN41 馬賽克也給換色(r45_ann_pop)
k ws.js "const cols = o.t === 'mosaic' ? '' :" "const cols = false ? '' :"
# AN42 匯出的線粗跟畫面不同比例(r45_ann_export_same)
k ws.js "lw = Math.max(1, (o.w || 3) * k);" "lw = Math.max(2, 3 * k);"
# AN43 又出現 ↖ 選取工具(r45_ann_no_sel_tool)
k ws.js "const ANN_TOOLS = [['rect', '▭ 框']," "const ANN_TOOLS = [['sel', '↖ 選取'], ['rect', '▭ 框'],"
# AN44 放大鏡又從原圖取樣(露出馬賽克底下;9ad07 讀碼 1;r45_ann_zoom_no_unmask)
k ws.js "x.save(); x.clip(); x.drawImage(base || s, o.a.x - R / k / z," "x.save(); x.clip(); x.drawImage(s, o.a.x - R / k / z,"
# AN45 底圖沒先蓋上馬賽克(r45_ann_zoom_no_unmask)
k ws.js "g.drawImage(s, 0, 0); for (const o of ANN.ops) if (o.t === 'mosaic') annOp(g, o, 1, s); return c;" "g.drawImage(s, 0, 0); return c;"
# AN46 搬走馬賽克沒標「這塊不再遮住了」(9ad07 讀碼 2;r45_ann_unveil)
k ws.js "else if (o && o.t === 'mosaic' && was) annUnveil(was);" ""
# AN47 刪掉馬賽克沒標(r45_ann_unveil)
k ws.js "if (x.closest('[data-annpdel]')) { annSnap(); if (o.t === 'mosaic') annUnveil(o.r);" "if (x.closest('[data-annpdel]')) { annSnap();"
# AN48 大圖的馬賽克格子不跟著放大(afb95 L1;r45_ann_mosaic_cell)
k ws.js "return Math.max(12, Math.ceil(Math.min(w, h) / 60)); }" "return 12; }"
# AN49 小圖的格子小於 12(r45_ann_mosaic_cell 反方向)
k ws.js "return Math.max(12, Math.ceil(Math.min(w, h) / 60)); }" "return Math.max(6, Math.ceil(Math.min(w, h) / 60)); }"
# AN50 畫面上的格子沒用同一個值(r45_ann_mosaic_cell)
k ws.js "const cell = Math.max(1, Math.round(annCell(s) * k))," "const cell = Math.max(6, Math.round(12 * k)),"
# AN51 格子照裁切後的圖算(先裁小再打馬賽克就變弱;afb95 附錄 6;r45_ann_mosaic_cell)
k ws.js "const g = (typeof ANN === 'object' && ANN && ANN.img) || s," "const g = s,"
# AN52 標註的編輯列收起來時(hidden)還是被 display:flex 撐開,浮在圖上擋住、按了沒反應(aeb5c VERIFY-r45-pv2-ann M1;reason: hidden_beats_display)
k ws.css ".annc .annpop[hidden]{display:none}" ".annc .annpop[data-x]{display:none}"
# AN53 號碼工具放好一個之後,下一下點空白先被當「取消選取」,連點三下只放兩個(aeb5c VERIFY-r45-pv2-ann L1;reason: r45_ann_num_one_click_each)
k ws.js "    if (!moved && ANN.sel != null && ANN.tool !== 'num') { ANN.sel = null;" "    if (!moved && ANN.sel != null) { ANN.sel = null;"
# AN54 按 🗑 刪掉 / 改色之後編輯列藏起來或重畫,焦點掉到 body,⌘Z / Esc 沒反應(aeb5c 預覽 3 andymini 實走、9ad07 讀碼;reason: r45_ann_focus_after_hide)
k ws.js "  function annPop() { const a0 = annFocusFrom(); annPop0(); annFocusBack(a0); }" "  function annPop() { const a0 = annFocusFrom(); annPop0(); }"
# AN55 列整排重畫、按的那顆被換掉(不在畫面上了)時不認,焦點留在 body(9ad07 讀碼的第 2 處;reason: r45_ann_focus_after_redraw)
k ws.js "if (document.activeElement !== a || !a.isConnected || a.disabled ||" "if (a.disabled ||"
# AN56 ↶ 復原到底那顆被停用,焦點跟著掉(reason: r45_ann_focus_after_disable)
k ws.js "  function annBtns() { const a0 = annFocusFrom(); annBtns0(); annFocusBack(a0); }" "  function annBtns() { const a0 = annFocusFrom(); annBtns0(); }"
# AN57 改字框按 Esc 收起來,焦點掉到 body(reason: r45_ann_focus_after_text)
k ws.js "e.stopPropagation(); ANN.el.focus({ preventScroll: true }); } // 改字框收起來" "e.stopPropagation(); } // 改字框收起來"
# AN58 改字框按 Enter 放好字收起來,焦點掉到 body(reason: r45_ann_focus_after_text)
k ws.js "t._i = null; ANN.el.focus({ preventScroll: true }); annDraw();" "t._i = null; annDraw();"
# AN59 復原之後只是點一下選取，「重做」就沒了(reason: r46_ann_select_keeps_redo)
k ws.js "ANN.future = ANN.fut0 || [];" ""
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-ws-ann-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-ws-ann-b58db: 全咬"
