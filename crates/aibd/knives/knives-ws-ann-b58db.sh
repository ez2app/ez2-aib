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
k ws.js "    if (ANN.crop && ANN.tool !== 'crop') {" "    if (ANN.crop) {"
# AN3 一進來沒有整張選好(r45_ann_crop_tool)
k ws.js "    annCrop({ x: 0, y: 0, w: img.naturalWidth || img.width, h: img.naturalHeight || img.height });" "    void 0;"
# AN4 裁切工具沒把已畫的跟著搬(r45_ann_crop_tool)
k ws.js "o.r = { x: o.r.x - r.x, y: o.r.y - r.y, w: o.r.w, h: o.r.h };" "o.r = o.r;"
# AN5 工具列沒有 ✂ 裁切(r45_ann_crop_tool)
k ws.js "['text', 'T 文字'], ['crop', '✂ 裁切']];" "['text', 'T 文字']];"
# AN6 工具名不在翻譯表(r45_ann_lang)
k r40/r40-i18n.js "    '✂ 裁切': [" "    '✂ 剪裁': ["
# AN7 號碼不會自動加一(r45_ann_num)
k ws.js "const n = ANN.ops.filter((o) => o.t === 'num').length + 1;" "const n = 1;"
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
# AN17 截完不跳選單(r45_shot_pick_hooked)
k ws.js "CT.note = ''; CT.shotPick = CT.att.length - 1; render(); // §2" "CT.note = ''; render(); // §2"
# AN18 沒有存檔的路也放「進入設計」(按了沒反應;先紅 branch_only_act_not_gated,r45_shot_pick 也守)
k ws.js "const design = ctHas('design_put') ?" "const design = true ?"
# AN19 拿掉沒拿掉那一張(r45_shot_pick)
k ws.js "if (m === 'drop') { CT.att.splice(k, 1); return render(); }" "if (m === 'drop') { return render(); }"
# AN20 標註後送沒開那一張的標註窗(r45_shot_pick)
k ws.js "im.onload = () => annBuild(im, true, k); im.src = a.full || a.thumb; return render(); }" "return render(); }"
# AN21 選取工具點了不會選中(r45_ann_edit)
k ws.js "const i = annHit(p); ANN.sel = i >= 0 ? i : null;" "const i = -1; ANN.sel = null;"
# AN22 拖右下角不改大小、當成搬(r45_ann_edit)
k ws.js "if (ANN.grab.size) annGrabSize(o, p); else annGrabMove(" "if (false) annGrabSize(o, p); else annGrabMove("
# AN23 Delete 沒刪選中的(r45_ann_delete)
k ws.js "e.preventDefault(); ANN.ops.splice(ANN.sel, 1); ANN.sel = null;" "e.preventDefault(); ANN.sel = null;"
# AN24 工具列拖不動(r45_ann_bar_drag)
k ws.js "T.addEventListener('pointermove', (e) => { if (!g) return;" "T.addEventListener('pointermove', (e) => { if (true) return;"
# AN25 拖到按鈕上也當成拖工具列(按鈕按不到;r45_ann_bar_drag)
k ws.js "if (e.target.closest('button,input,select')) return; const b = T.getBoundingClientRect()" "const b = T.getBoundingClientRect()"
# AN26 進入設計不先講「所有 AI 都讀得到」就存(afb95 L1;先紅 branch_only_act_not_gated,r45_shot_design 也守)
k ws.js "if (m === 'design' && a && ctHas('design_put')) { CT.shotDesign = true; return render(); }" "if (m === 'design' && a && ctHas('design_put')) m = 'designok';"
# AN27 送 design_put 帶的不是上傳的 media_id(r45_shot_design)
k ws.js "act('design_put', { media_id: String(a.id) })" "act('design_put', { media_id: String(a.full) })"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-ws-ann-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-ws-ann-b58db: 全咬"
