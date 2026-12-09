#!/usr/bin/env bash
# aib-knives: os=unix
# N1–N37。通知位置拆兩種(aeb5c 12-08,SPEC-notice-placement-5b560-1208;Andy 19:5x「只有需要人按的,才在對話框上方,框再向中心內縮 30%」、
# 20:0x「等你決定」也比照;5b560 定 a–e):要人按的(你被問的題目、每一席的等你決定、人格提案、下一步停住 / 要你做)在輸入框正上方那一疊
# (.needs,寬 70% 置中、窄視窗全寬、不自動消失、每張標席、最多 3 張 + 還有 N 則);一般通知一律右下。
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
# N4 共同對話的輸入框上面沒有那一疊(紅在 needs_not_above_input shared)
k apps/web/dist/ws.js '${needsHtml()}${chatTools()}<div class="send"><textarea class="inp" id="inp" rows="2" placeholder="寫給大家' '${chatTools()}<div class="send"><textarea class="inp" id="inp" rows="2" placeholder="寫給大家'
# N5 等你決定卡沒標是哪一席(紅在 needs_card_no_seat)
k apps/web/dist/ws.js 'h: `<div class="nwho">@${esc(seatShort(s))}</div>${h}` });' 'h });'
# N6 一次露出 4 張(紅在 needs_cap_3)
k apps/web/dist/ws.js '  const NEED_SHOW = 3;' '  const NEED_SHOW = 4;'
# N7 那一疊不是 70% 置中(紅在 needs_not_70_centered)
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
# N14 右下那一疊蓋得到上方那一疊的鈕(紅在 nt_avoid_needs)
k apps/web/dist/ws.js "'.rcol .ec.l1, .rcol .dqbox, .askbar button, .needs button, [data-send]'" "'.rcol .ec.l1, .rcol .dqbox, .askbar button, [data-send]'"
# N15 輸入框被那一疊擠出畫面時不收卡(5b560 #967 ①)(紅在 needs_fit_hide_from_end)
k apps/web/dist/ws.js 'for (let i = cards.length - 1; i > 0 && over > 0; i--)' 'for (let i = cards.length - 1; i > 0 && over > 1e9; i--)'
# N16 那一疊會捲卻沒登記,重畫後捲回頂(紅在 sc_css_not_listed)
k apps/web/dist/ws.js "'.fpcbox', '.nlist', '.tpb', '.cmdh', '.bigpeek'," "'.fpcbox', '.tpb', '.cmdh', '.bigpeek',"
# N17 上方那一疊裡到上限的卡,上限改了 / 關掉也不回倒數(18992 #959 L1 疊上來)(紅在 need_held_not_back)
k apps/web/dist/ws.js 'if (!here || ntHeldOff(m)) ntBack(m); else ' 'if (!here) ntBack(m); else '
# N18 回右下時計時器沒重開(只剩上方的卡時計時器是停的)(紅在 nt_back_no_timer)
k apps/web/dist/ws.js $'    if (!NT.timer) { NT.last = Date.now(); NT.timer = setInterval(() => ntTick(Date.now()), 100); }\n    setTimeout(ntPaint, 0);' '    setTimeout(ntPaint, 0);'
# N19 回右下滿了不收最新那則(超過三張)(紅在 nt_back_over_max)
k apps/web/dist/ws.js $'    if (NT_MAX <= NT.items.length) ntPark(NT.items.pop()); // 跟 ntPush 同一條規則\n    ntSortIn(NT.items, m);' '    ntSortIn(NT.items, m);'
# N20 上方那張卡的次數讀現在的設定(紅在 need_card_number_live)
k apps/web/dist/ws.js '<b>${esc(ntWs(m.res, who, m.hn))}</b>' '<b>${esc(ntWs(m.res, who))}</b>'
# N21 「還有 N 則」又疊在卡上(蓋住第二張的鈕)(5b560 #967 ②)(紅在 needs_more_over_cards)
k apps/web/dist/ws.css '.needs>.more{align-self:center;' '.needs>.more{position:sticky;bottom:0;align-self:center;'
# N22 收掉的卡沒算進「還有 N 則」(紅在 needs_fit_hide_from_end)
k apps/web/dist/ws.js 'const r = (Number(more.dataset.rest) || 0) + hid;' 'const r = (Number(more.dataset.rest) || 0);'
# N23 對話區不先縮,卡先被收(紅在 needs_fit_tl_first)
k apps/web/dist/ws.js 'if (cut > 0) { tl.style.minHeight' 'if (cut > 1e9) { tl.style.minHeight'
# N24 展開全部 / 只有一張時沒在自己框裡捲(紅在 needs_fit_one_card_scrolls)
k apps/web/dist/ws.js "list.style.maxHeight = h + 'px'; return back(); }" 'return back(); }'
# N25 搜尋 / 分類畫面照樣把卡搬上去(看不見)(18992 #967 L1)(紅在 need_moved_without_slot)
k apps/web/dist/ws.js '    if (!NT.slot) return false; // 18992' '    if (false) return false; // 18992'
# N26 視窗變矮不重算(紅在 needs_fit_not_wired)
k apps/web/dist/ws.js "window.addEventListener('resize', () => { if (S.needsFold && window.innerHeight > (S.needsFoldH || 0) + 40) { S.needsFold = false; return render(); } needsFit(); }, { passive: true });" ''
# N27 收掉的卡 / 藏著的「還有 N 則」照樣顯示(class 的 display 蓋過 hidden)(紅在 needs_hidden_still_shown)
k apps/web/dist/ws.css '.needs .ncard[hidden],.needs>.more[hidden]{display:none}' ''
# N28 只量到輸入框,沒算外面幾層的下 padding / 框線(整頁照樣超出、會捲)(紅在 needs_fit_tl_first)
k apps/web/dist/ws.js 'let over = Math.ceil(box.getBoundingClientRect().bottom + tail + ' 'let over = Math.ceil(box.getBoundingClientRect().bottom + '
# N29 量完不把對話區捲回去(放開高度時被夾掉;重畫 / 倒數時一直跳)(5b560 / Andy r4)(紅在 needs_fit_tl_jumps)
k apps/web/dist/ws.js '    needMore(more, hid); back();' '    needMore(more, hid);'
# N30 重畫時用新 #tl 被夾過的位置(往上捲過的人每次重畫被拉一下)(紅在 needs_fit_tl_clamped_top)
k apps/web/dist/ws.js 'y0 = keep && Number.isFinite(keep.top) ? keep.top : tl ? tl.scrollTop : 0;' 'y0 = tl ? tl.scrollTop : 0;'
# N31 倒數每一格去動對話區(r4 的墊高 / 捲到底)(紅在 nt_tick_moves_layout)
k apps/web/dist/ws.js '    m.left -= dt; ntBar(m);' "    m.left -= dt; ntBar(m); ntPad(document.getElementById('tl'), 0);"
# N32 量完不管有沒有被夾到都寫回捲動(打斷平滑捲動)(9ad07 / 18992 #967 L1)(紅在 needs_fit_writes_unclamped)
k apps/web/dist/ws.js 'if (S.tlFree) { if (tl.scrollTop !== y0) tl.scrollTop = y0; }' 'if (S.tlFree) { tl.scrollTop = y0; }'
# N33 沒有那一疊的畫面也去放開高度、寫捲動(9ad07 / 18992 #967 L1)(紅在 needs_fit_writes_without_stack)
k apps/web/dist/ws.js "if (!list || !send) { if (had) { tl.style.maxHeight = ''; tl.style.minHeight = ''; back(); } return; }" "if (!list || !send) { if (tl) tl.scrollTop = S.tlFree ? y0 : 1e9; return; }"
# N34 Andy 12-08 r5:標籤回到 flex:none 佔一整欄、內文被擠成窄欄(紅在 nt_next_label_squeezes_text)
k apps/web/dist/ws.css '.nnext b{flex:1 1 100%;min-width:0;overflow-wrap:anywhere;color:var(--gold2)}' '.nnext b{flex:none;min-width:0;overflow-wrap:anywhere;color:var(--gold2)}'
# N35 卡沒有 60% 上限、「現在就送」被推出畫面(紅在 nt_card_over_60vh)
k apps/web/dist/ws.css '.nwrap{display:flex;flex-direction:column;max-height:min(60vh,var(--ntcap,60vh))}' '.nwrap{display:flex;flex-direction:column}'
# N36 5b560 12-09:上限不看必避區,卡高到撞上右欄待決卡、整堆讓位(紅在 nt_cap_not_under_cover)
k apps/web/dist/ws.js 'for (const r of av) if (r.left < x1 && r.right > x0 && r.top < yb) lim = Math.max(lim, r.bottom);' 'for (const r of av) if (r.left < x1 && r.right > x0 && r.top < yb) lim = Math.max(lim, 0);'
# N37 9ad07 #973 L1:縮成窄版時寬版的上限還留著,卡被限在 120px(紅在 nt_cap_kept_when_narrow)
k apps/web/dist/ws.js "    else if (b.style.getPropertyValue('--ntcap')) { b.style.removeProperty('--ntcap'); h = b.offsetHeight; }" "    else if (b.style.getPropertyValue('--ntcap') === 'x') { b.style.removeProperty('--ntcap'); h = b.offsetHeight; }"
