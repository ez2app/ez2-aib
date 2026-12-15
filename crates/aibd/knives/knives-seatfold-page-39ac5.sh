#!/usr/bin/env bash
# aib-knives: os=unix
# 席的對話窗收合(39ac5 12-07;5b560 q_7d4c4f073b44b769,Andy 同意):它說的每一段是一張卡,最新一段展開、舊的收;
# 席在跑時全收,只留「在跑」那一列;「最新」在全部列上判(只畫最近 200 列之前);點開 / 收起記在 S.msgOpen。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, sf_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# F1 每段都開(不收)
kf ws.js '() => r.mk(r.key === newest ? O[r.key] !== false : O[r.key] === true)' '() => r.mk(true)'
# F2 在跑時沒全收(最新一段照開)
kf ws.js "    if (!busy) for (let i = rows.length - 1; i >= 0; i--) if (rows[i].key) { newest = rows[i].key; break; }" "    for (let i = rows.length - 1; i >= 0; i--) if (rows[i].key) { newest = rows[i].key; break; }"
# F3 新一段進來,原本最新那段沒收回
kf ws.js "if (S.tlFree) foldKeep(O, was[scope]); else delete O[was[scope]]; }" "if (S.tlFree) foldKeep(O, was[scope]); else { } }"
# F4 點開的舊段不記(只看是不是最新)
kf ws.js "r.key === newest ? O[r.key] !== false : O[r.key] === true" "r.key === newest"
# F5 席窗沒接收合(還是直接畫)
kf ws.js "tlCap('seat:' + s.seat_id, seatFold(rows, 'seat:' + s.seat_id))" "tlCap('seat:' + s.seat_id, rows.map((r) => r.h))"
# F6 它說的話不是卡(沒有 data-mkey,點不開也收不起)
kf ws.js '<div class="msg out fold" data-mkey="${esc(key)}" data-lazy="1">' '<div class="msg out fold" data-lazy="1">'
# F7 收起來的那一行沒有開頭幾個字
kf ws.js '${open ? '"''"' : `<span class="msg-pv">' '${open ? '"''"' : `<span class="msg-pvx">'
# F8 同一則裡兩段字用同一個鍵(一段開、另一段跟著開)
kf ws.js "const key = 'o:' + (it.event_id || it.sequence || it.occurred_at) + ':' + ci," "const key = 'o:' + (it.event_id || it.sequence || it.occurred_at),"
# F9 收起的卡也畫全文(aeb5c L1:1000 則 DOM 917 → 2117)
kf ws.js '    if (!open) return `<div class="msg out fold" data-mkey="${esc(key)}" data-lazy="1">${head}</div>`;' ''
# F10 頭像每一張卡都重算
kf ws.js "(LG != null ? LG : (LG = " "(null != null ? LG : (LG = "
# F11 全部列都先產生 HTML(不等 tlCap 切)
kf ws.js "    return rows.map((r) => (r.mk ? () => r.mk(" "    return rows.map((r) => (r.mk ? r.mk("
# F12 點開收起的卡不重畫(看不到全文):先紅在 dead_button;拿掉那條檢查也紅在 sf_lazy_open_renders_full(aeb5c REVIEW-seatfold-cc6ac6aebb L1)
kf ws.js "        if (open && mEl.dataset.lazy) render();" ""
# 頭像的品牌圖只放一份(39ac5 12-08,aeb5c REVIEW-seatfold-8f79bf0e67 L1:1000 則頁面 465 KB)
# F13 每張卡照舊帶整段 data: 圖
kf ws.js "LG = typeof logo === 'function' ? lgLite(logo(" "LG = typeof logo === 'function' ? ((x) => x)(logo("
# F14 每次都再建一張樣式表
kf ws.js "    if (lgBgReady.ok !== undefined) return lgBgReady.ok;" ""
# F15 不支援時也換掉 <img>(頭像變空白)
kf ws.js "(lgBgReady() ? String(h).replace(" "(true ? String(h).replace("
# F16 背景沒有照 <img> 的留白與置中(頭像變大、偏)
kf ws.css "background-origin:content-box;background-clip:content-box}" "}"
# F17 收起的卡把全文塞進預覽那一行(不截 120 字;aeb5c REVIEW-seatfold-cc6ac6aebb N1)
kf ws.js ".trim().slice(0, 120))}</span>\`}<span class=\"msg-tm\">" ".trim())}</span>\`}<span class=\"msg-tm\">"
# F18 收起的卡也畫複製與 ☆(合 main 後;收起的卡只該畫一行)
kf ws.js "open ? \`\${copyBtn(ok, tx)}" "true ? \`\${copyBtn(ok, tx)}"
