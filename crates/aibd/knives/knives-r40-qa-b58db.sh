#!/usr/bin/env bash
# aib-knives: os=any
# r44 問答鈕與小卡(apps/web/dist/r40/r40-qa-btn.js;b58db 12-17):刀照目標檔分(DESIGN-dev-optimize 第 8 條),只錨 r40-qa-btn.js 與它的接線
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# QA1 數字算成全部的對數，不是還沒答的(r44_qa_btn_count_asked)
k r40/r40-qa-btn.js "filter((x) => x && x.state === 'asked' && x.session_live !== false).length" "length"
# QA2 本席的窗也問全部(reason: r44_qa_btn_count_asked —— 它斷言本席送的是 scope:'seat'、seat 是這一席;r44_qa_btn_shared_all 守的是反方向,見 QA2b)
k r40/r40-qa-btn.js "act(s ? { type: 'qa_list', scope: 'seat', seat: s, limit: 50 } :" "act(false ? { type: 'qa_list', scope: 'seat', seat: s, limit: 50 } :"
# QA2b 共同對話的窗只問某一席,看不到全部的問答(reason: r44_qa_btn_shared_all —— 斷言共同對話送 scope:'all';9ad07 TOOL-page-knife-own 12-18 原本 QA2 點這條但它不紅)
k r40/r40-qa-btn.js ": { type: 'qa_list', scope: 'all', limit: 50 });" ": { type: 'qa_list', scope: 'seat', seat: s, limit: 50 });"
# QA3 舊 aibd 沒有 qa_list 也給能按的鈕(r44_qa_btn_html)
k r40/r40-qa-btn.js "if (!ok) return '<span class=\"tabw tqaw\" data-r40qaw><button type=\"button\" class=\"bt tab tqa zero\" data-r40qa disabled" "if (false) return '<span class=\"tabw tqaw\" data-r40qaw><button type=\"button\" class=\"bt tab tqa zero\" data-r40qa disabled"
# QA4 按下沒告訴浮板(r44_qa_btn_toggle)
k r40/r40-qa-btn.js "window.dispatchEvent(new CustomEvent('r40qa:toggle'," "void (new CustomEvent('r40qa:toggle',"
# QA5 範圍外的檔案也畫成可看的檔卡(r44_qa_cards_fixture)
k r40/r40-qa-btn.js "if (!c.in_scope) return" "if (false) return"
# QA6 網址太長也給預覽鈕(r44_qa_cards_fixture)
k r40/r40-qa-btn.js "else if (c.can_preview) body =" "else if (c.can_preview || c.shown_whole === false) body ="
# QA7 不是 https 的網址也做成連結(r44_qa_cards_escape)
k r40/r40-qa-btn.js "const href = /^https:\/\//.test(String(c.url || '')) ? esc(c.url) : '';" "const href = esc(c.url);"
# QA8 別站標題沒跳脫(r44_qa_cards_escape)
k r40/r40-qa-btn.js '<b data-no-t>${esc(p.title)}</b>' '<b data-no-t>${p.title}</b>'
# QA9 只貼圖的問沒寫「(圖片)」(r44_qa_q_text)
k r40/r40-qa-btn.js "if (pair.attach_only || !pair.q) return '(圖片)';" ""
# QA10 同一張縮圖每次都問(r44_qa_thumb_data_url)
k r40/r40-qa-btn.js "if (!TH.has(sha)) { const r" "if (true) { const r"
# QA11 ws.js 收到 qa.changed 沒叫重數(r44_qa_btn_hooked;實測先紅 r40_frame_flag)
k ws.js "if (R40_FRAME && blk.includes('\"qa.changed\"')) window.dispatchEvent(new CustomEvent('r40qa:changed'));" "if (false) window.dispatchEvent(new CustomEvent('r40qa:changed'));"
# QA12 問答四語少了(r44_qa_lang)
k r40/r40-i18n.js "    '問答': ['Q&A'," "    '問答x': ['Q&A',"
# QA13 浮板在也不叫它的 toggle(39ac5 介面;r44_qa_btn_uses_board)
k r40/r40-qa-btn.js "if (P()) { P().toggle(); inject(); return; }" ""
# QA14 浮板發的未答數不認五碼(r44_qa_btn_uses_board)
k r40/r40-qa-btn.js "(d.seat === s || s.replace(/^seat_/, '').startsWith(String(d.seat)))" "(d.seat === s)"
# QA15 只畫「它答」那幾張時，預覽的 idx 用錯(r44_qa_cards_split_keeps_idx)
k r40/r40-qa-btn.js "card(c, all.indexOf(c) >= 0 ? all.indexOf(c) : xs.indexOf(c), pair && pair.id)" "card(c, xs.indexOf(c), pair && pair.id)"
# QA16 小卡內文改回 .qab(撞到問答板本身:fixed、沒開時看不到;r44_qacard_class_no_clash)
k r40/r40-qa-btn.js '<div class="qacb"><b class="qach" data-no-t>' '<div class="qab"><b class="qach" data-no-t>'
# QA17 網域那行改回 .qah(撞到板子標頭;r44_qacard_class_no_clash)
k r40/r40-qa-btn.js '<b class="qach" data-no-t>' '<b class="qah" data-no-t>'
# QA18 浮板一載好(關著)鈕就不重數(aeb5c r44 M2;r44_qa_btn_counts_when_board_shut)
k r40/r40-qa-btn.js "() => { if (shown()) return; nFor = null; inject(); }" "() => { if (P()) return; nFor = null; inject(); }"
# QA19 停掉的那一場沒答的也算(r44_qa_btn_counts_when_board_shut)
k r40/r40-qa-btn.js " && x.session_live !== false)" ")"
# QA20 讀完 /now 沒接上補狀態那一步:這一輪還在跑也寫閒置(aeb5c r44 M3;r44_running_turn_is_not_idle)
k r40/chat-boot.js "Object.assign(A, window.__actTurn(next))" "Object.assign(A, next)"
# QA21 那一輪結束還留在「想與回覆」(r44_running_turn_is_not_idle)
k r40/chat-boot.js "if (A[c].tn && !T[c]) A[c]" "if (false) A[c]"
# QA22 等你決定也被蓋成「想與回覆」(r44_running_turn_is_not_idle)
k r40/chat-boot.js "if (!A[c] || A[c].r === 'idle') A[c]" "if (true) A[c]"
# QA23 深色的連結網址又回到瀏覽器預設藍(aeb5c r44 N1 f-04;r45_qa_link_readable)
k r40/r40-extra.css ".qac .qacb>a{color:var(--gold);text-decoration:underline;" ".qac .qacb>a{text-decoration:underline;"
# QA24 淺色的連結網址用淺金(對白底不夠;r45_qa_link_readable)
k r40/r40-extra.css ":root[data-theme=light] .qac .qacb>a,:root[data-theme=light] .qac.qa-link .qach{color:var(--gold-tx)}" ""
# QA25 小鈕的底寫死淺灰(深色淺字配淺底;aeb5c r44 N2 f-06;r45_art_copy_btn_themed)
k r40/r40-extra.css "border-radius:6px;background:var(--panel2);color:var(--text);cursor:pointer}" "border-radius:6px;background:#efefef;color:var(--text);cursor:pointer}"
# QA26 小鈕的字寫死白(淺色白字配淺底;f-09;r45_art_copy_btn_themed)
k r40/r40-extra.css "border-radius:6px;background:var(--panel2);color:var(--text);cursor:pointer}" "border-radius:6px;background:var(--panel2);color:#fff;cursor:pointer}"
# QA27 「回到最新」不在底邊正中(Andy 定案的新樣子取代 f-10 的靠右;r45_tl_end_capsule_contrast)
k ws.css "position:sticky;bottom:10px;align-self:center;z-index:2;" "position:sticky;bottom:10px;align-self:flex-end;z-index:2;"
# QA28 「回到最新」的底又變透明,兩個字疊著看得到(aeb5c f-10;r45_tl_end_capsule_contrast)
k ws.css "color:var(--gold-pale,#f0d68c);background:var(--gold-cap,#14110a);" "color:var(--gold-pale,#f0d68c);background:transparent;"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-qa-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-qa-b58db: 全咬"
