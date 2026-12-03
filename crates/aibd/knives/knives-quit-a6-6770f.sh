#!/usr/bin/env bash
# 6770f 「結束 AIB」A6 與待辦 13(c2f0b FINDINGS-andywin-nowin A6、REVIEW-quitbtn N1 / N2;ebab8 12-03 23:29 疊 #915):
# 結束之後斷線不再同時寫「連不上 AIB(重試中)」;送出後斷線說可能已結束;page_only 說只有內建頁能結束。
# k broken turns the_page_is_checked_without_a_browser (ws-static) red. 每把都跑、最後彙總。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# QA1 結束後的斷線照樣寫連不上(兩句矛盾)
k 'else if (e && e.status === 0) { if (S.aq && S.aq.done) S.banner = null; else {' 'else if (e && e.status === 0) { if (false) S.banner = null; else {'
# QA2 送出後斷線寫成「沒結束成」
k 'Q.err = e && e.status === 0 ? aqW('\''lost'\'') :' 'Q.err = false ? aqW('\''lost'\'') :'
# QA3 page_only 印原始碼
k 'rs === '\''page_only'\'' ? aqW('\''pageOnly'\'') :' 'false ? aqW('\''pageOnly'\'') :'
if [ -n "$KNIFE_MISS" ]; then echo "knives-quit-a6-6770f: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-quit-a6-6770f: 全咬"
