#!/usr/bin/env bash
# aib-knives: os=unix
# N1–N37。通知位置拆兩種(aeb5c 12-08,SPEC-notice-placement-5b560-1208;Andy 19:5x「只有需要人按的,才在對話框上方,框再向中心內縮 30%」、
# 20:0x「等你決定」也比照;5b560 定 a–e):要人按的(你被問的題目、每一席的等你決定、人格提案、下一步停住 / 要你做)在輸入框正上方那一疊
# 一般通知一律右下。12-10 Andy 改定:要人按的卡只在「待決」分頁,輸入框上方只剩提案結果一句(.needs);量高、收卡的 N6、N15、N21–N24、N26–N30、N32、N33 跟著拿掉。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, needs_* / need_* / nt_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# N1 停住(held)的下一步當一般通知留在右下(紅在 need_class held)
k apps/web/dist/ws.js 'const L = NT.items.filter(ntStay); if (!L.length)' "const L = NT.items.filter((m) => ntStay(m) && m.res !== 'held'); if (!L.length)"
# N2 一般通知又貼著輸入框(紅在 nt_general_sticks_to_input)
k apps/web/dist/ws.js $'  function ntPlace(b) {\n    const w = b.offsetWidth' $'  function ntPlace(b) {\n    if (ntAnchor(b)) return true;\n    const w = b.offsetWidth'
# N3 等你決定又浮在席窗最上方(紅在 needs_old_place_kept)
k apps/web/dist/ws.js '${seatInbox(s)}${judgeRowFor(s)}<div class="tl" id="tl">' '${seatInbox(s)}${judgeRowFor(s)}${decideBox(s)}<div class="tl" id="tl">'
# N4 共同對話的輸入框上面沒有提案結果那一句(紅在 needs_not_above_input shared)
k apps/web/dist/ws.js '${needsHtml()}${chatTools()}<div class="send"><textarea class="inp" id="inp" rows="2" placeholder="寫給大家' '${chatTools()}<div class="send"><textarea class="inp" id="inp" rows="2" placeholder="寫給大家'
# N5 等你決定卡沒標是哪一席(紅在 needs_card_no_seat)
k apps/web/dist/ws.js 'h: `<div class="nwho">@${esc(seatShort(s))}</div>${h}` });' 'h });'
# N7 提案結果那一句不是 70% 置中(紅在 needs_not_70_centered)
k apps/web/dist/ws.css '.needs{width:70%;margin:6px auto 4px;' '.needs{width:100%;margin:6px 0 4px;'
# N8 窄視窗不回全寬(紅在 needs_narrow_not_full)
k apps/web/dist/ws.css '@media (max-width:700px){.needs{width:100%}}' ''
# N9 人格提案卡又畫在右欄等你決定頂端(紅在 needs_pp_still_in_rcol)
k apps/web/dist/ws.js '    const rd = rdc + ezal + (ppq.n ?' '    const rd = rdc + ezal + ppq.h + (ppq.n ?'
# N10 那一席已動了(打字 / 換下一步)卡還留著(紅在 needs_gone_kept)
k apps/web/dist/ws.js 'else if (ntStayGone(m)) needDrop(m); }' '}'
# N11 停住的卡沒搬出右下(畫的時候沒叫 ntToNeed)(紅在 need_move_not_wired)
k apps/web/dist/ws.js $'    if (typeof document === \'undefined\' || !document.body) return;\n    ntToNeed();\n' $'    if (typeof document === \'undefined\' || !document.body) return;\n'
# N12 按 ✕ 沒收掉(紅在 needs_clicks_not_wired)
k apps/web/dist/ws.js 'const m = needOf(nx.dataset.needx); if (m) needDrop(m); return render(); }' 'const m = needOf(nx.dataset.needx); return render(); }'
# N13 那一疊會滑入 / 淡出(要人按的不自動動)(紅在 needs_animates)
k apps/web/dist/ws.css '.needs{width:70%;margin:6px auto 4px;display:flex;' '.needs{width:70%;margin:6px auto 4px;transition:opacity .3s;display:flex;'
# N14 右下那一疊蓋得到「待決」浮出框的鈕(紅在 nt_avoid_needs)
k apps/web/dist/ws.js "'.rcol .ec.l1, .rcol .dqbox, .askbar button, .tabpop button, [data-send]'" "'.rcol .ec.l1, .rcol .dqbox, .askbar button, [data-send]'"
# N16 分頁的清單會捲卻沒登記,重畫後捲回頂(紅在 sc_css_not_listed)
k apps/web/dist/ws.js "'.fpcbox', '.tpb', '.cmdh', '.bigpeek'," "'.fpcbox', '.cmdh', '.bigpeek',"
# N17 上方那一疊裡到上限的卡,上限改了 / 關掉也不回倒數(18992 #959 L1 疊上來)(紅在 need_held_not_back)
k apps/web/dist/ws.js 'if (!here || ntHeldOff(m)) ntBack(m); else ' 'if (!here) ntBack(m); else '
# N18 回右下時計時器沒重開(只剩上方的卡時計時器是停的)(紅在 nt_back_no_timer)
k apps/web/dist/ws.js $'    if (!NT.timer) { NT.last = Date.now(); NT.timer = setInterval(() => ntTick(Date.now()), 100); }\n    setTimeout(ntPaint, 0);' '    setTimeout(ntPaint, 0);'
# N19 回右下滿了不收最新那則(超過三張)(紅在 nt_back_over_max)
k apps/web/dist/ws.js $'    if (NT_MAX <= NT.items.length) ntPark(NT.items.pop()); // 跟 ntPush 同一條規則\n    ntSortIn(NT.items, m);' '    ntSortIn(NT.items, m);'
# N20 上方那張卡的次數讀現在的設定(紅在 need_card_number_live)
k apps/web/dist/ws.js '<b>${esc(ntWs(m.res, who, m.hn))}</b>' '<b>${esc(ntWs(m.res, who))}</b>'
# N25 搜尋 / 分類畫面照樣把卡搬上去(看不見)(18992 #967 L1)(紅在 need_moved_without_slot)
k apps/web/dist/ws.js '    if (!NT.slot) return false; // 18992' '    if (false) return false; // 18992'
# N31 倒數每一格去動對話區(r4 的墊高 / 捲到底)(紅在 nt_tick_moves_layout)
k apps/web/dist/ws.js '    m.left -= dt; ntBar(m);' "    m.left -= dt; ntBar(m); ntPad(document.getElementById('tl'), 0);"
# N34 Andy 12-08 r5:標籤回到 flex:none 佔一整欄、內文被擠成窄欄(紅在 nt_next_label_squeezes_text)
k apps/web/dist/ws.css '.nnext b{flex:1 1 100%;min-width:0;overflow-wrap:anywhere;color:var(--gold2)}' '.nnext b{flex:none;min-width:0;overflow-wrap:anywhere;color:var(--gold2)}'
# N35 卡沒有 60% 上限、「現在就送」被推出畫面(紅在 nt_card_over_60vh)
k apps/web/dist/ws.css '.nwrap{display:flex;flex-direction:column;max-height:min(60vh,var(--ntcap,60vh))}' '.nwrap{display:flex;flex-direction:column}'
# N36 5b560 12-09:上限不看必避區,卡高到撞上右欄待決卡、整堆讓位(紅在 nt_cap_not_under_cover)
k apps/web/dist/ws.js 'for (const r of av) if (r.left < x1 && r.right > x0 && r.top < yb) lim = Math.max(lim, r.bottom);' 'for (const r of av) if (r.left < x1 && r.right > x0 && r.top < yb) lim = Math.max(lim, 0);'
# N37 9ad07 #973 L1:縮成窄版時寬版的上限還留著,卡被限在 120px(紅在 nt_cap_kept_when_narrow)
k apps/web/dist/ws.js "    else if (b.style.getPropertyValue('--ntcap')) { b.style.removeProperty('--ntcap'); h = b.offsetHeight; }" "    else if (b.style.getPropertyValue('--ntcap') === 'x') { b.style.removeProperty('--ntcap'); h = b.offsetHeight; }"
