#!/usr/bin/env bash
# aib-knives: os=unix
# P1–P23。截圖貼上 → 輸入框上方縮圖(aeb5c 12-08,SPEC-paste-image-thumbs-5b560-1208;Andy「截圖貼回對話框，要能有縮圖在對話框上方」):
# 四個訊息框(#inp)貼上 / 拖入圖 ⇒ attAdd 成 64×64 縮圖(≤4、只收 png/jpg/webp/gif、≤12 MB),不先跳標註大窗;送出前 attBlock 擋。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, att_* / chat_tools_row_missing) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# P1 共同對話的框被設成 disabled(貼上接不到)(紅在 att_box_not_inp)
k apps/web/dist/ws.js $'placeholder="寫給大家;要誰接手就 @ 誰${sendHint(\'送出\')}">' $'placeholder="寫給大家;要誰接手就 @ 誰${sendHint(\'送出\')}" disabled>'
# P2 樹項目對話上方沒有縮圖列(既有 chat_tools_row_missing 守)(紅在 chat_tools_row_missing)
k apps/web/dist/ws.js '${needsHtml()}${chatTools()}<div class="send"><textarea class="inp" id="inp" rows="2" placeholder="對這一項' '${needsHtml()}<div class="send"><textarea class="inp" id="inp" rows="2" placeholder="對這一項'
# P3 貼上又先跳標註大窗(紅在 att_paste_not_to_thumbs)
k apps/web/dist/ws.js $'    if (fs.length) { e.preventDefault(); attAdd(fs); return; }\n    const t = e.clipboardData.getData' $'    if (fs.length) { e.preventDefault(); annOpen(fs[0], false); return; }\n    const t = e.clipboardData.getData'
# P4 拖入多張只收一張(紅在 att_drop_not_to_thumbs)
k apps/web/dist/ws.js 'const fs = attImgs(e.dataTransfer.files); if (fs.length) { e.preventDefault(); dropHintOff(); attAdd(fs); return; }' 'const fs = attImgs(e.dataTransfer.files); if (fs.length) { e.preventDefault(); dropHintOff(); attAdd(fs.slice(0, 1)); return; }'
# P5 唯讀(匯入信)的框也收圖(紅在 att_paste_on_disabled_box)
k apps/web/dist/ws.js $'t.tagName === \'TEXTAREA\' && !t.disabled);' $'t.tagName === \'TEXTAREA\');'
# P6 什麼圖都收(svg / bmp)(紅在 att_type_whitelist)
k apps/web/dist/ws.js 'const ATT_OK = /^image\/(png|jpeg|webp|gif)$/,' 'const ATT_OK = /^image\//,'
# P7 超過 12 MB 也收(紅在 att_size_12mb)
k apps/web/dist/ws.js 'if (f.size > ATT_BYTES) {' 'if (f.size > ATT_BYTES * 2) {'
# P8 收到第 5 張(紅在 att_max_4)
k apps/web/dist/ws.js 'const room = Math.max(0, ATT_MAX - CT.att.length - CT.txt.length);' 'const room = Math.max(0, ATT_MAX + 1 - CT.att.length - CT.txt.length);'
# P9 送出不先看附圖(紅在 att_send_not_gated)
k apps/web/dist/ws.js '    { const why = attBlock(kind); if (why) { CT.note = why; return render(); } }' ''
# P10 共同對話帶縮圖照送(圖丟了)(紅在 att_block_not_seat)
k apps/web/dist/ws.js $'    if (kind !== \'seat\') return \'附圖現在只能在單席對話送' $'    if (kind === \'x\') return \'附圖現在只能在單席對話送'
# P11 沒存進 AIB 的圖照送(紅在 att_block_no_media_put)
k apps/web/dist/ws.js 'if (CT.att.some((a) => !a.id)) return' 'if (CT.att.some((a) => a.id === 0)) return'
# P12 圖還在存就送(紅在 att_block_busy)
k apps/web/dist/ws.js $'    if (CT.att.some((a) => a.busy)) return \'圖還在存,等一下再送\';\n' ''
# P13 縮圖不是 64×64(紅在 att_thumb_not_64)
k apps/web/dist/ws.css '.atimg{width:64px;height:64px;' '.atimg{width:40px;height:28px;'
# P14 png 沒存進 AIB(紅在 att_add_two)
k apps/web/dist/ws.js $'if (ctHas(\'media_put\')) { const r = await act(\'media_put\', { data_base64:' $'if (ctHas(\'media_put\') && it.f.type === \'image/webp\') { const r = await act(\'media_put\', { data_base64:'
# P15 讀不了的圖留著空格(紅在 att_unreadable_dropped)
k apps/web/dist/ws.js $'      if (!it.thumb) { const i = CT.att.indexOf(it); if (i >= 0) CT.att.splice(i, 1); }\n' ''
# P16 點縮圖不放大(紅在 att_big_not_wired)
k apps/web/dist/ws.js $'    const atb = x.closest(\'[data-attbig]\'); if (atb) return attBig(Number(atb.dataset.attbig));' $'    const atb = x.closest(\'[data-attbig]\'); if (atb) return;'
# P17 回信時圖被默默丟下(紅在 att_block_cinb_answer)
k apps/web/dist/ws.js $'    if (S.cinbAns && S.cinbAns.seat === S.mode) return \'回信這條路還不帶圖' $'    if (S.cinbAns && S.cinbAns.seat === \'x\') return \'回信這條路還不帶圖'
# P18 送出途中再貼的圖被默默清掉(afb95 L1)(紅在 att_send_keeps_late_paste)
k apps/web/dist/ws.js 'CT.att = CT.att.filter((a) => !sent.includes(a));' 'CT.att = [];'
# P19 jpg 不收(afb95 N2)(紅在 att_jpeg_taken)
k apps/web/dist/ws.js 'const ATT_OK = /^image\/(png|jpeg|webp|gif)$/,' 'const ATT_OK = /^image\/(png|webp|gif)$/,'
# P20 又轉成 PNG 送(8 MB jpg 變 20 MB 被 413;18992 M1)(紅在 att_sends_original_bytes)
k apps/web/dist/ws.js $'{ data_base64: url.slice(url.indexOf(\',\') + 1), mime: it.f.type }' '{ png_base64: annB64(attCanvas(img, 0)) }'
# P21 413 落到通用句(紅在 att_err_too_large)
k apps/web/dist/ws.js $'return c === \'too_large\' ?' $'return c === \'too_big\' ?'
# P22 標註後太大講不清楚(紅在 att_err_annotated_too_large)
k apps/web/dist/ws.js 'annSay(attErr(e, true), true)' $'annSay(\'存圖失敗:\' + errText(e), true)'
# P23 長文附件(B42)不算進 4 個(紅在 att_max_counts_text)
k apps/web/dist/ws.js 'const room = Math.max(0, ATT_MAX - CT.att.length - CT.txt.length);' 'const room = Math.max(0, ATT_MAX - CT.att.length);'
