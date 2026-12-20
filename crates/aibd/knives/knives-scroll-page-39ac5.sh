#!/usr/bin/env bash
# aib-knives: os=unix
# 對話區跟不跟新輸出捲(39ac5 12-07;Andy「往上拉時會一直被拉下來」,5b560 派):只看使用者有沒有往上捲。
# 往上捲一下就鬆開;捲回最底(2 px 內)或按「回到最新」才再跟;換窗重設。舊的「離底部 30 px 內就當貼底」拿掉。
# 重畫時對話區的捲動節點留著、只換內容(滾輪要絲滑);「回到最新」只在下面有新的才出現、一直佔位。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, tl_* / tlcap_* / fk_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# S1 重畫時又用離底部 30 px 判貼底 — 核:tl_redraw_follow_by_intent
kf ws.js 'return t ? { top: t.scrollTop, atEnd: !S.tlFree } : null; })();' 'return t ? { top: t.scrollTop, atEnd: t.scrollTop + t.clientHeight >= t.scrollHeight - 30 } : null; })();'
# S2 只畫 200 列的貼底也回到 30 px — 核:tlcap_follow_by_intent
kf ws.js '    const atEnd = !old || !S.tlFree;' '    const atEnd = !old || old.scrollTop + old.clientHeight >= old.scrollHeight - 30;'
# S3 往上捲不鬆開 — 核:tl_free_on_small_scroll_up
kf ws.js 'else if (!fresh && y < tlScrolled.y && !S.tlFree) tlLetGo(t);' ';'
# S4 捲回最底不再跟 — 核:tl_follow_again_at_end
kf ws.js '    if (end) S.tlFree = false; else if' '    if (false) S.tlFree = false; else if'
# S5 換了新節點的第一下就判往上(重畫時的寫回被當成使用者往上捲) — 核:tl_new_node_not_judged
kf ws.js 'else if (!fresh && y < tlScrolled.y && !S.tlFree)' 'else if (y < (tlScrolled.y || 1e9) && !S.tlFree)'
# S6 沒有「回到最新」鈕 — 核:tl_end_button_wired
kf ws.js "    if (x.closest('[data-tlend]')) return tlEnd();" ''
# S7 換窗沒重設 — 核:tl_free_reset_on_switch
kf ws.js 'S.tlWin = {}; S.tlFree = false; S.tlFreeN = 0; tlGlideStop(); S.mode = m;' 'S.tlWin = {}; S.tlFreeN = 0; tlGlideStop(); S.mode = m;'
# S8 滾輪往上沒鬆開(捲動事件前就來的重畫) — 核:tl_free_listeners
kf ws.js "  el.addEventListener('wheel', (e) => { if (e.deltaY < 0) tlWheelUp(e); }" "  el.addEventListener('wheel', (e) => { if (false) tlWheelUp(e); }"
# S9 對話區在頂端、或滾的是裡面能捲的區塊,滾輪往上也鬆開(aeb5c REVIEW-scroll-a66b059e9c L1) — 核:tl_wheel_at_top_keeps_follow、tl_wheel_inner_scroller_keeps_follow
kf ws.js "|| !t.contains(e.target) || t.scrollTop <= 0) return;" "|| !t.contains(e.target)) return;"
# S10 往上捲離底「回到最新」不出現,要等新列(9ad07 q_9d7271ca:Andy 定案改成往上捲就出現;b58db 改刀,原意相反;tl_end_shown_when_scrolled_up)
kf ws.js "t.classList.toggle('free', !!S.tlFree); //" "t.classList.toggle('free', !!S.tlFree && t.childElementCount > (S.tlFreeN || 0)); //"
# S11 「回到最新」出現 / 消失改高度(往下捲到底會跳) — 核:tl_end_css_no_height_change
kf ws.css '.tl>.tlend{display:inline-flex;visibility:hidden;' '.tl>.tlend{display:none;visibility:hidden;'
# S12 重畫整個換掉捲動節點(滾輪落在舊節點、平滑捲動被打斷) — 核:tl_node_kept_same_window
kf ws.js "const t = fkMode === S.mode ? document.getElementById('tl') : null;" "const t = false ? document.getElementById('tl') : null;"
# S13 捲動節點留著時還寫回位置(打斷正在捲的平滑動畫) — 核:tl_kept_no_scroll_write
kf ws.js "if (!tlKept || !keepScroll || keepScroll.atEnd) t.scrollTop" "if (true) t.scrollTop"
# S14 留下的捲動節點沒換內容 — 核:fk_tl_content_swapped
kf ws.js "        if (lk && lk === T) tlPatch(o, n);" "        if (lk && lk === T) { }"
# S15 先捲再放「回到最新」(鈕佔位,停在離底 29 px、不再跟) — 核:tl_mark_then_scroll
kf ws.js "    if (t) { tlEndMark(t); if (!tlKept" "    if (t) { if (!tlKept"
# (c) 滑鼠滾輪一格平滑走完(5b560 (c);Andy「滾輪向上划動時會太快,要絲滑優雅」)
# S16 不攔原生(還是一格 1 幀跳完,又多一段補間) — 核:sm_notch_glides
kf ws.js "    e.preventDefault(); A.total = want;" "    A.total = want;"
# S17 觸控板也接手(把慣性捲動吃掉) — 核:sm_trackpad_120_native
kf ws.js "    if (Math.abs(Math.abs(wd) - 3 * Math.abs(e.deltaY)) <= 2) return 'pad';" ""
# S18 減少動態設定開著也補間 — 核:sm_still_native
kf ws.js "tlWheelKind(e) !== 'mouse' || tlStill()) return;" "tlWheelKind(e) !== 'mouse') return;"
# S19 一格瞬間走完(沒有補間) — 核:sm_notch_glides
kf ws.js "at = A.total * (1 - Math.pow(1 - p, 3))" "at = A.total"
# S20 連滾不累加(第二格把第一格剩下的丟掉) — 核:sm_notches_stack
kf ws.js "Math.sign(A.total - A.done) === Math.sign(dy) ? A.total - A.done : 0" "0"
# S21 不夾在頂 / 底之間(在頂端還攔住滾輪) — 核:sm_at_top_native
kf ws.js "    if (!want) return; // 已經到邊" "    if (false) return; // 已經到邊"
# S22 按「回到最新」不停掉補間(兩段捲動打架) — 核:sm_end_button_cancels
kf ws.js "function tlEnd() { tlGlideStop(); S.tlFree = false;" "function tlEnd() { S.tlFree = false;"
# S23 一開始就掛會攔的監聽(觸控板每段手勢的第一個事件都要等主執行緒;aeb5c REVIEW-scroll-c-190d77ca55 L1) — 核:sm_wired_on_tl_only
kf ws.js "t.addEventListener('wheel', tlWheelWatch, { passive: true }); }" "t.addEventListener('wheel', tlWheelSmooth, { passive: false }); }"
# S24 內層自己能捲的區塊也接手 — 核:sm_inner_native
kf ws.js "/(auto|scroll)/.test(getComputedStyle(x).overflowY)) return; // 裡面的區塊這個方向還捲得動" "false) return; // 裡面的區塊這個方向還捲得動"
# S25 已經鬆開時往上捲又重記列數(有新列後「回到最新」又藏起來)(aeb5c REVIEW-preview-scroll-0b29656480 L2) — 核:tl_free_scroll_up_again_keeps_count
kf ws.js "else if (!fresh && y < tlScrolled.y && !S.tlFree) tlLetGo(t);" "else if (!fresh && y < tlScrolled.y) tlLetGo(t);"
# S26 已經鬆開時滾輪往上又重記列數 — 核:tl_free_wheel_again_keeps_count
kf ws.js "if (!t || S.tlFree || !e.target.closest" "if (!t || !e.target.closest"
# S27 減少動態仍平滑捲到底(aeb5c L3) — 核:tl_end_reduced_motion_jumps
kf ws.js "behavior: rm ? 'auto' : 'smooth'" "behavior: 'smooth'"
# S28 減少動態仍淡入淡出 — 核:tl_end_css_reduced_motion
kf ws.css '@media (prefers-reduced-motion:reduce){.tl>.tlend{transition:none}}' ''
# (c2) 判到滑鼠才掛會攔的,看到觸控板型就拆(5b560;aeb5c REVIEW-scroll-c-190d77ca55 L1 L2)
# S29 判到滑鼠也不掛(滾輪又變回一格瞬跳) — 核:sm_watch_arms_on_mouse
kf ws.js "    if (k === 'mouse' && !t._tla) {" "    if (false) {"
# S30 看到觸控板也不拆(之後觸控板一直要等主執行緒) — 核:sm_watch_disarms_on_pad
kf ws.js "t.removeEventListener('wheel', tlWheelSmooth, { passive: false }); tlGlideStop(); }" "tlGlideStop(); }"
# S31 wheelDeltaY 不是 120 的倍數也當滑鼠 — 核:sm_kind_wd_not_120_native
kf ws.js "    return wd % 120 === 0 && Math.abs(e.deltaY) >= 16 ? 'mouse' : '';" "    return 'mouse';"
# S32 deltaMode 是「行」(Firefox 滑鼠)不接手 — 核:sm_line_mode_down
kf ws.js "    if (e.deltaMode === 1) return 'mouse';" ""
# S33 連滾時開第二條 rAF 鏈(兩倍快) — 核:sm_one_frame_chain
kf ws.js "    if (!A.on) { A.on = true; requestAnimationFrame(tlGlide); }" "    A.on = true; requestAnimationFrame(tlGlide);"
# S34 內層區塊已捲到邊仍讓它(對話框那一格照原生整格跳) — 核:sm_inner_at_edge_glides
kf ws.js "(e.deltaY < 0 ? x.scrollTop > 0 : x.scrollTop + x.clientHeight < x.scrollHeight - 1) && " ""
# aeb5c REVIEW-scroll-c2-9410a1b391 N1–N3
# S35 頁模式(deltaMode 2)也當滑鼠(一頁被當 deltaY 個像素補間) — 核:sm_kind_page_mode_big_native
kf ws.js "    if (!wd || e.deltaMode !== 0) return '';" "    if (!wd) return '';"
# S36 減少動態開著仍掛會攔的監聽 — 核:sm_watch_still_no_arm
kf ws.js "{ if (tlStill()) return; tlWheelWatch.armed = 1;" "{ tlWheelWatch.armed = 1;"
# S37 判到滑鼠不記下來(換窗後第一格又照原生跳) — 核:sm_watch_remembers_mouse
kf ws.js "tlWheelWatch.armed = 1; t._tla = 1;" "t._tla = 1;"
# S38 換了新的 #tl 不照樣掛上 — 核:sm_new_tl_rearms
kf ws.js "    if (t && !t._tla && tlWheelWatch.armed && t.addEventListener && !tlStill()) {" "    if (false) {"
# S39 看到觸控板型不忘掉(換窗後觸控板又要等主執行緒) — 核:sm_watch_pad_forgets_on_new_tl
kf ws.js "else if (k === 'pad' && (t._tla || tlWheelWatch.armed)) { tlWheelWatch.armed = 0; t._tla = 0;" "else if (k === 'pad' && t._tla) { t._tla = 0;"
# S40 小量(< 16 px)又剛好 120 倍數的判成滑鼠(慢慢滑的觸控板被攔下來補間 = 停一下;Andy 12-08) — 核:sm_kind_small_is_mouse
kf ws.js "return wd % 120 === 0 && Math.abs(e.deltaY) >= 16 ? 'mouse' : '';" "return wd % 120 === 0 ? 'mouse' : '';"
# S41 觸控板一串中混進像滑鼠的一個就掛會攔的監聽 — 核:sm_slow_pad_mixed_mouse_glides
kf ws.js "k = k0 === 'mouse' && tlPadNear() ? '' : k0;" "k = k0;"
# S42 不記最後一次看到觸控板的時間 — 核:sm_watch_arms_right_after_pad
kf ws.js "    if (k0 === 'pad') tlWheelWatch.padAt = performance.now();" ""
# S43 不能攔的事件也補間(原生已捲,再補一段 = 跳一下) — 核:sm_uncancelable_glides
kf ws.js "e.defaultPrevented || e.cancelable === false || tlWheelKind(e)" "e.defaultPrevented || tlWheelKind(e)"
# S44 觸控板之後馬上又可以判滑鼠 — 核:sm_watch_arms_right_after_pad
kf ws.js "const TL_PAD_HOLD = 1000;" "const TL_PAD_HOLD = 0;"
