#!/usr/bin/env bash
# aib-knives: os=any
# 新主版外框(feat/new-main-ui-r36-39ac5-1215;9ad07 PLAN-8小時換主版、18992 REVIEW-new-main-ui-r36-c595b520c L2)
# 每一把改壞 ws.js 一處,要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;
# 後面的 reason 是 ws-static 裡守這一處的那一條。收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# NM1 舊三欄又切得回去,classic(np_classic_still_reachable)
k 'const useNewUi = !R40_FRAME; //' 'const useNewUi = !R40_FRAME && npTabGet() !== '\''classic'\''; //'
# NM2 專案 / AI / 設定頁按「+ AI 夥伴」不出視窗(np_add_dialog_hidden)
k '<main class="np-body">${addDlg}${body}' '<main class="np-body">${body}'
# NM3 四語少一種(np_lang_row_short)
k '['\''專案'\'', '\''Projects'\'', '\''プロジェクト'\'', '\''프로젝트'\''],' '['\''專案'\'', '\''Projects'\'', '\''プロジェクト'\''],'
# NM4 M1 頂列沒有「待決策 N」(np_decide_no_way_in)
k '<div class="np-head-r">${npDqBtn()}' '<div class="np-head-r">'
# NM5 M1 按了打不開事件欄(np_decide_no_way_in)
k '${body}${npEvPanel()}</main>' '${body}</main>'
# NM6 M2 急停鈕不見(np_tickstop_gone)
k '${npInbBtn()}${tickStop()}<span class="np-lang">' '${npInbBtn()}<span class="np-lang">'
# NM7 遮住時還送得出去(np_cover_lets_send)
k '    if (S.npLocked) return; // 18992 L1' '    // 18992 L1'
# NM8 遮住時焦點還在輸入框(np_cover_lets_send)
k 'if (a && a !== document.body && typeof a.blur === '\''function'\'') a.blur();' ''
# NM9 預設又會每 5 分鐘遮住(np_idle_default_on)
k '      let v = 0; //' '      let v = 300; //'
# NM10 遮住又寫成鎖定(np_cover_says_lock)
k '['\''畫面已遮住'\'', '\''Screen covered'\'',' '['\''畫面已遮住'\'', '\''Screen locked'\'','
# NM11 移動滑鼠不算有在動(np_idle_ignores_mouse)
k 'for (const ev of ['\''pointermove'\'', '\''wheel'\'', '\''touchstart'\'', '\''scroll'\''])' 'for (const ev of [])'
# NM12 左欄少了排程(np_left_tabs)
k '[['\''ai'\'', '\''AI'\''], ['\''proj'\'', '\''專案'\''], ['\''sched'\'', '\''排程'\'']]' '[['\''ai'\'', '\''AI'\''], ['\''proj'\'', '\''專案'\'']]'
# NM13 遮住鈕又用鎖頭(np_cover_lock_icon)
k 'aria-label="閒置自動遮住">👁 <b>' 'aria-label="閒置自動遮住">🔒 <b>'
# NM14 用網址的碼配好後又問要不要用同一組碼重新配對(np_repair_asks_same_code)
k 'sessionStorage.setItem(KEY, cred); S.repairCode = '\'''\'';' 'sessionStorage.setItem(KEY, cred);'
# NM15 A2 新手指引又蓋在對話上(np_tour_over_chat)
k '  const NP_NO_TOUR = true;' '  const NP_NO_TOUR = false;'
# NM16 A3 登入頁又出六步清單(np_login_checklist)
k '${esc(uiW('\''inbox'\''))}</a></div>${pairHtml()}`;' '${esc(uiW('\''inbox'\''))}</a></div>${guidePreHtml()}${pairHtml()}`;'
# NM17 B1 分頁沒有圖示(np_tabs_no_icons)
k 'data-nptab="${k}">${TI[k] || '\'''\''}<span>' 'data-nptab="${k}"><span>'
# NM18 B2 在用時不寫使用中(np_lock_not_in_use)
k 'padStart(2, '\''0'\'') : '\''使用中'\'';' 'padStart(2, '\''0'\'') : '\''不遮'\'';'
# NM19 B3 頂列沒有語系(np_head_no_lang)
k '<span class="np-lang">${langSel()}</span>' ''
# NM20 已配好的頁網址換成新碼卻不問(np_repair_new_code_silent;afb95 N2)
k 'token()) { S.repairCode = nc; render(); }' 'token()) { render(); }'
# NM21 閒置遮住沒有計時器,頁面安靜就永遠不遮(np_idle_no_timer;b58db 走查)
k '    npIdleT = setTimeout(npIdleTick, left > 30 ? (left - 30) * 1000 : 1000);' ''
# NM22 遠離最後 30 秒也每秒醒來(np_idle_renders_early;9ad07 R13/R15)
k 'setTimeout(npIdleTick, left > 30 ? (left - 30) * 1000 : 1000)' 'setTimeout(npIdleTick, 1000)'
# NM25 有動作不重掛計時器,到期時間沒往後(np_idle_touch_rearm)
k '    npIdleArm(); // 到期時間往後 ⇒ 重掛' ''
# NM26 分頁藏起來計時器還在跑(np_idle_hidden_timer;R15)
k ' && document.hidden) return;' ' && false) return;'
# NM23 遮住時鍵盤還碰得到後面(np_cover_keyboard_behind;aeb5c R2)
k 'sib.inert = true; NP_INERT.add(sib);' 'NP_INERT.add(sib);'
# NM24 打開畫面後 inert 沒拿掉(np_cover_keyboard_behind)
k 'for (const e of NP_INERT) e.inert = false;' ''
# NM27 頂列沒有「預覽 N」(np_head_no_preview;aeb5c 煙霧 M1)
k 'AIB</span>${pvBox()}${npSq()}</div>' 'AIB</span>${npSq()}</div>'
# NM28 在預覽裡也出預覽鈕(np_preview_btn_in_preview)
k '    if (inPreview() || !S.pvs) return '\'''\'';' '    if (!S.pvs) return '\'''\'';'
# NM29 頂列沒有搜尋框(np_head_no_search)
k 'AIB</span>${pvBox()}${npSq()}</div>' 'AIB</span>${pvBox()}</div>'
# NM30 在專案 / AI / 設定頁打字搜尋,結果畫在看不到的共同對話(np_search_hidden_tab)
k '{ S.npSqFrom = npTabGet(); npTabSet('\''talk'\''); render(); }' '{ S.npSqFrom = npTabGet(); }'
# NM31 頂列「預覽」不翻(np_head_pv_lang)
k '    ['\''預覽'\'', '\''Previews'\'', '\''プレビュー'\'', '\''미리보기'\''],' ''
# NM32 頂列搜尋框的「搜尋」不翻(np_head_pv_lang;afb95 N2)
k '    ['\''搜尋'\'', '\''Search'\'', '\''検索'\'', '\''검색'\''],' ''
# NM33 清空搜尋不回原本的分頁(np_search_no_way_back;18992 N2)
k 'SR.seq++; S.sr = null; npSqBack(); render(); return; }' 'SR.seq++; S.sr = null; render(); return; }'
# NM34 回原分頁的函式沒作用(np_search_no_way_back)
k '  function npSqBack() { if (S.npSqFrom) { npTabSet(S.npSqFrom); S.npSqFrom = '\'''\''; } }' '  function npSqBack() { }'
# NM35 回原分頁後沒清 npSqFrom,之後在共同對話清空又被彈回(np_search_no_way_back;18992 N6)
k '{ npTabSet(S.npSqFrom); S.npSqFrom = '\'''\''; } }' '{ npTabSet(S.npSqFrom); } }'
# NM36 舊版面:到期後第一下沒蓋住(r47_np_idle_wake_covers)
k 'if (!S.npLocked && npIdleGet() && npIdleLeft() === 0) { render(); return true; }' ''
# NM37 舊版面:那一下的點擊沒吃掉(r47_np_idle_wake_covers)
k $'if (e.type === \'pointerdown\') npEat = Infinity;' ''
# NM38 舊版面:到期後那一下沒先攔(r47_np_idle_wake_covers)
k $'for (const ev of [\'pointerdown\', \'pointerup\', \'pointercancel\', \'keydown\', \'click\']) window.addEventListener(ev, npIdleFirst, true);' '// 拿掉'
# NM39 舊版面:按住 Enter 不放會接著按到「打開畫面」(r47_np_idle_held_key)
k $'if (S.npLocked && e.type === \'keydown\' && e.repeat) return stop();' ''
# NM40 舊版面:程式自己叫的點擊也算有人在用(按下去那一支)(r47_np_idle_page_click)
k 'if (e.isTrusted === false) return;' ''
# NM41 舊版面:程式自己叫的點擊也算有人在用(滑過那一支)(r47_np_idle_page_click)
k 'if (e && e.isTrusted === false) return;' ''
# NM42 舊版面:按住再放,跟著來的點擊沒吃掉(r47_np_idle_held_press)
k 'if (npEat === Infinity) npEat = Date.now() + 700; return;' 'npEat = 0; return;'
# NM0 對照刀(R18):只在一行註解後面加字,page_static 要照樣綠
cargo run -q --locked -p aib-xtask -- knife-control --name NM0 \
  --mark apps/web/dist/ws.js '// 有動作:重算到期時間、重掛那一個計時器;正在倒數就馬上換回「使用中」。遮住時不算(只有按「打開畫面」才打開)' \
  --run 'test the_page_is_checked_without_a_browser=1' --tail the_page_is_checked \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS NM0 對照刀不綠" >&2; }

# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-new-main-ui-39ac5: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-new-main-ui-39ac5: 全咬"
