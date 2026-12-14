#!/usr/bin/env bash
# aib-knives: os=unix
# 6770f 「結束 AIB」A6 與待辦 13(c2f0b FINDINGS-andywin-nowin A6、REVIEW-quitbtn N1 / N2;ebab8 12-03 23:29 疊 #915):
# 結束之後斷線不再同時寫「連不上 AIB(重試中)」;送出後斷線說可能已結束;page_only 說只有內建頁能結束。
# QD:Andy 12-03 23:50 警告視窗:取消不送、確定才送、202 後換靜態卡停輪詢試關頁、其他分頁同收。
# k broken turns the_page_is_checked_without_a_browser (ws-static) red. 每把都跑、最後彙總。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# QA1 結束後的斷線照樣寫連不上(兩句矛盾)
k 'else if (S.aq && (S.aq.done || S.aq.lost)) S.banner = null; else {' 'else if (false) S.banner = null; else {'
# QA2 送出後斷線寫成「沒結束成」
k 'Q.err = e && e.status === 0 ? aqW('\''lost'\'') :' 'Q.err = false ? aqW('\''lost'\'') :'
# QA3 page_only 印原始碼
k 'rs === '\''page_only'\'' ? aqW('\''pageOnly'\'') :' 'false ? aqW('\''pageOnly'\'') :'
# QD1 取消也送出結束
k 'if (x.closest('\''[data-aqno]'\'')) { if (S.aq) S.aq.ask = false; render(); return; }' 'if (x.closest('\''[data-aqno]'\'')) { if (S.aq) S.aq.ask = true; await aqGo(); return; }'
# QD2 按結束不跳警告視窗
k 'const dlg = Q.ask && !Q.busy ?' 'const dlg = false ?'
# QD3 警告視窗不說這一頁也會關
k '<p><b>${esc(aqW('\''askPage'\''))}</b></p>' ''
# QD4 202 後不換靜態卡(留能按的舊畫面)
k 'document.body.innerHTML = `<main class="aqend"' 'void `<main class="aqend"'
# QD5 202 後計時器照跑(還在輪詢)
k 'for (let i = top; i > 0; i--) { clearTimeout(i); clearInterval(i); }' 'for (let i = 0; i > 0; i--) { clearTimeout(i); clearInterval(i); }'
# QD6 202 後還能連 AIB
k 'window.fetch = () => Promise.reject(new Error('\''aib_quit'\''));' 'void 0;'
# QD7 不告訴其他分頁
k 'new BroadcastChannel('\''aib-quit'\'').postMessage(maybe ? '\''maybe'\'' : '\''quit'\'');' 'void 0;'
# QD8 其他分頁收到不收
k 'if (m && (m.data === '\''quit'\'' || m.data === '\''maybe'\'')) aqHeard(m.data);' 'if (false) aqHeard(m.data);'
# QD9 不試著關頁
k 'try { window.close(); }' 'try { void 0; }'
# QD10 202 後不收尾
k 'render(); if (Q.done) aqEnd(false);' 'render(); if (Q.done) {}'
# QD11 送出後沒回答仍寫重試中(fc7f9 N1)
k '(S.aq.done || S.aq.lost)' '(S.aq.done)'
# QD12 送出後沒回答不換卡(兩句矛盾)
k 'else if (Q.lost) aqEnd(false, true);' ';'
# QD13 收到廣播不先問 AIB 在不在
k 'if (!up) { aqEnd(true, kind === '\''maybe'\''); return; }' '{ aqEnd(true, kind === '\''maybe'\''); return; }'
# QD14 沒回答也廣播成已結束
k 'maybe ? '\''maybe'\'' : '\''quit'\''' ''\''quit'\'''
# QD15 Esc 不取消
k 'if (e.key === '\''Escape'\'') { e.preventDefault(); S.aq.ask = false;' 'if (false) { e.preventDefault(); S.aq.ask = false;'
# QD16 可能結束也關頁
k 'if (!maybe) { try { window.close();' 'if (true) { try { window.close();'
# QD17 聽到結束後斷線仍寫重試中(f163c M1)
k 'if (S.aq && S.aq.heard && !S.aq.ended) aqEnd(true, S.aq.heard === '\''maybe'\''); else if' 'if (false) aqEnd(true, S.aq.heard === '\''maybe'\''); else if'
# QD18 health 5xx 也當 AIB 還在(f163c N1)
k 'up = !!(r && r.ok);' 'up = !!r;'
# QD19 其他分頁只問幾秒就放棄(fc7f9 N1)
k 'for (let i = 0; i < 15; i++) {' 'for (let i = 0; i < 5; i++) {'
# QW1 health 說 quitting 仍清掉 heard(有夥伴時收尾 >15 秒,真停又寫重試中;f163c / ebab8 12-04 00:16)
k 'if (!winding) { if (!Q.ended) Q.heard = null; return; }' 'if (true) { if (!Q.ended) Q.heard = null; return; }'
# QW2 答得到又沒說 quitting 仍留 heard(睡眠喚醒 / 換版重啟時整頁誤換成已結束;fc7f9 L1)
k 'if (!winding) { if (!Q.ended) Q.heard = null; return; }' 'if (!winding) { return; }'
# QW3 aibd 沒在結束時 health 也說 quitting(其他分頁一直等、之後斷線誤換卡)
python3 -I scripts/knife.py crates/aibd/src/api.rs '        "quitting": crate::quit::quitting(),' '        "quitting": (true || crate::quit::quitting()), // knife' \
  --expect-fail only_the_confirmed_page_ends_aib_and_every_other_ask_leaves_it_running \
  -- cargo test -p aibd --locked --test quit_api only_the_confirmed_page_ends_aib_and_every_other_ask_leaves_it_running || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS api.rs: quitting" >&2; }
# QW4 quitting 回 false(問過一次後又說沒在結束;3e53b 條件 4)
python3 -I scripts/knife.py crates/aibd/src/quit.rs '    times_asked() > 0' '    times_asked() > 1 // knife' \
  --expect-fail quit::tests::a_waiting_server_is_woken_and_a_later_one_is_not \
  -- cargo test -p aibd --locked --lib quit::tests::a_waiting_server_is_woken_and_a_later_one_is_not || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS quit.rs: quitting one way" >&2; }
# QW5 health 不說 quitting(其他分頁收尾時清掉 heard、真停又寫重試中)
python3 -I scripts/knife.py crates/aibd/src/api.rs '        "quitting": crate::quit::quitting(),' '        "quitting": (false && crate::quit::quitting()), // knife' \
  --expect-fail api::tests::health_says_quitting_once_a_page_asked_and_keeps_saying_it \
  -- cargo test -p aibd --locked --lib api::tests::health_says_quitting_once_a_page_asked_and_keeps_saying_it || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS api.rs: health quitting" >&2; }
if [ -n "$KNIFE_MISS" ]; then echo "knives-quit-a6-6770f: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-quit-a6-6770f: 全咬"
