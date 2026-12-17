#!/usr/bin/env bash
# aib-knives: os=any
# r44 問答板(39ac5;DESIGN-qa-pair-9ad07-1217 r6 §0.5 D、§0.6;r40/r40-qa.js、r40/r40-qa.css)。只錨這兩支(刀照目標檔分,dev-optimize 第 8 條)。
# 每一把改壞一處,要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面的 reason 是 ws-static 裡守這一處的那一條。
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/r40/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS r40/$1: $2" >&2; }; }
# QP1 最新一則不展開(r43_qa_newest_open)
k r40-qa.js "(ST.q ? true : p.id === ST.auto)" "(ST.q ? true : false)"
# QP2 收合卡沒有大綱(r43_qa_collapsed_outline)
k r40-qa.js $'esc(tr(\'大綱:\'))' $'esc(\'\')'
# QP3 釘住的一則不在最上(r43_qa_pinned_on_top)
k r40-qa.js "ST.page === 0 ? P.concat(L.slice(0, 1 + per))" "ST.page === 0 ? L.slice(0, 1 + per).concat(P)"
# QP4 問了但那一場已經不在,還畫「等它回答」(r43_qa_states_said)
k r40-qa.js $'p.session_live ? tr(\'等它回答…\') : tr(\'沒等到答\')' $'tr(\'等它回答…\')'
# QP5 問的原文被翻譯層換掉(r43_qa_text_not_translated)
k r40-qa.js '<div class="qatx" data-no-t>' '<div class="qatx">'
# QP6 共同對話也送本席(r43_qa_tabs_scope)
k r40-qa.js $'scope: ST.tab === \'seat\' && s ? \'seat\' : \'all\'' $'scope: ST.tab === \'seat\' ? \'seat\' : \'all\''
# QP7 5 秒內多次更新也每次換位(r43_qa_gap_5s)
k r40-qa.js "(quiet && now - ST.at >= GAP)" "(quiet)"
# QP8 排序反了:最舊的當最新(r43_qa_newest_open)
k r40-qa.js ".sort((a, b) => act(b) - act(a)).map((p) => p.id)" ".sort((a, b) => act(a) - act(b)).map((p) => p.id)"
# QP9 收合超過 10 則不換頁(r43_qa_page_at_10)
k r40-qa.js "P.concat(L.slice(0, 1 + per))" "P.concat(L.slice(0, 2 + per))"
# QP10 在第 2 頁有更新就被拉回第 1 頁(r43_qa_no_yank_on_page2)
k r40-qa.js "if (moved && ST.page > 0) ST.up += moved;" "if (moved && ST.page > 0) { ST.page = 0; ST.up += moved; }"
# QP11 新答案把使用者自己點開的收掉(r43_qa_user_open_kept)
k r40-qa.js "if (was && was !== ST.auto && ST.user[was] !== true) delete ST.user[was];" "if (was && was !== ST.auto) ST.user = {};"
# QP12 下緣貼到底,蓋到打字框與按鈕(r43_qa_never_covers_input)
k r40-qa.js "    bottom -= 8;" "    bottom = br.bottom;"
# QP13 240 上下來回換(r43_qa_small_no_flapping)
k r40-qa.js "if (ST.small ? h >= HIGH : h < LOW)" "if (ST.small ? h >= LOW : h < LOW)"
# QP14 改成由左滑入(r43_qa_slide_rtl)
k r40-qa.css "transform:translateX(calc(100% + 24px))" "transform:translateX(calc(-100% - 24px))"
# QP15 不管 reduced-motion(r43_qa_reduced_motion)
k r40-qa.css "@media (prefers-reduced-motion:reduce){.qab,.qab[data-open]{transform:none}}" "/* rm */"
# QP16 卡寬隨內容(r43_qa_equal_width)
k r40-qa.css ".qa{flex:none;width:100%;" ".qa{flex:none;width:auto;"
# QP17 釘住存在瀏覽器(r43_qa_pin_survives)
k r40-qa.js "    if (!ST.prefOk) return;" "    if (!ST.prefOk) { try { localStorage.setItem('aib.qa', '1'); } catch (e) { return; } return; }"
# QP18 釘住時 Esc 也收(r43_qa_pinned_esc)
k r40-qa.js "if (e.key === 'Escape' && ST.open && !ST.pin && (" "if (e.key === 'Escape' && ST.open && ("
# QP19 少一語(r40_r22_every_key)
k r40-qa.js $'\'被下一問蓋掉,沒答完\': \'Replaced by the next question before it answered\', ' ' '
# QP20 釘住時打字框 / 按鈕列也讓位(r43_qa_pin_keeps_input)
k r40-qa.css ">:is(.tl,.gzs){margin-right:calc(18px" ">:is(.tl,.gzs,.rowb){margin-right:calc(18px"
# QP21 回覆區太矮也不切成整塊(r43_qa_small_no_flapping)
k r40-qa.js "const area = rr.right - rr.left, w = ST.small ? area :" "const area = rr.right - rr.left, w = false ? area :"
# QP22 從共同對話換到一位,分頁還停在全席(r43_qa_room_follows)
k r40-qa.js "ST.tab = r ? 'seat' : 'all';" "ST.tab = r ? ST.tab : 'all';"
# QP23 左右照外框算,比回覆區多出一截(r43_qa_never_covers_input)
k r40-qa.js "const right = rr.right, left" "const right = rr.right + 22, left"
# QP24 別的訊息先進來(other_write)沒說原因(r43_qa_states_said)
k r40-qa.js "other_write: " "other_writeX: "
# QP25 共同對話的事件還帶五碼,鈕的數字不更新(r43_qa_group_event_seat_null)
k r40-qa.js "detail: { seat: c || null, unanswered: n }" "detail: { seat: c, unanswered: n }"
# QP26 收合的釘住卡看不出是釘住的(r43_qa_pinned_shows_pin)
k r40-qa.css ".qa[data-pin] .qatl," ".qa[data-pinX] .qatl,"

# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-r43-qa-board-39ac5: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r43-qa-board-39ac5: 全咬"
