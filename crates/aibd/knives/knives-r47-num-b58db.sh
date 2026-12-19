#!/usr/bin/env bash
# aib-knives: os=any
# r47 建議按鈕 A2(b58db 12-19;DESIGN-r47-reply-buttons r7 §7a):選項標號碼,整句只打數字 = 按那一顆;錨 ws.js 的 optSay / numOf / numLists / askTurn / numGo
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫先紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# NM1 鈕上沒有號碼(r47_ask_under_last_text)
k ws.js 'q.own.map(optSay).map((o) =>' 'q.own.map((o) =>'
# NM2 全形數字不認(r47_num_presses_button)
k ws.js 'const d = numHalf(t).trim();' $'const d = String(t || \'\').trim();'
# NM3 句子裡夾數字也算按鈕(r47_num_plain)
k ws.js $'return /^[1-6]$/.test(d) ? d : \'\';' $'const m = /[1-6]/.exec(d); return m ? m[0] : \'\';'
# NM4 有附件照樣當按鈕(r47_num_plain_when)
k ws.js 'if (CT.att.length || CT.txt.length || (CT.fil || []).length || (S.cinbAns && S.cinbAns.seat === seatId)) return null;' ''
# NM5 這一回合還沒做完也算(r47_num_plain_when)
k ws.js 'since); if (e < 0) return null;' 'since); if (e < 0) return [];'
# NM6 它又開了新的一回合，還按到舊題(r47_num_not_old_question)
k ws.js 'if (rows[i].rawTx || rows[i].wk || rows[i].end) return null;' 'void 0;'
# NM7 訊息裡另有清單，照樣猜(r47_num_list_asks)
k ws.js 'return odd ? {' 'return false ? {'
# NM8 清單跟選項一樣也停下來(r47_num_same_list_ok)
k ws.js $'L.join(\'\\n\') !== q.own.join(\'\\n\')' 'true'
# NM9 全形的清單沒認到(r47_num_list_asks)
k ws.js $'for (const l of numHalf(tx).split(\'\\n\'))' $'for (const l of String(tx || \'\').split(\'\\n\'))'
# NM10 沒有的號碼不說(r47_num_none)
k ws.js $'{ key: \'none|\' + card, msg: \'numnone\' }' 'null'
# NM11 題目換了還照舊那句送(r47_num_shown_is_sent)
k ws.js $'if ((N ? N.key : \'\') !== was) { numPaint(typed); return true; }' 'if (false) { numPaint(typed); return true; }'
# NM12 照原字送出沒用(r47_num_raw)
k ws.js 'if (raw || !numD(typed)) return false;' 'if (!numD(typed)) return false;'
# NM13 連打兩次 1,第二次不說(r47_num_twice_once)
k ws.js 'A[k].at === key && A[k].own.length) ?' 'false) ?'
# NM14 沒送成也清掉打的字(r47_num_refused_keeps_text)
k ws.js 'if (!R || R.text !== say || !/^(done|late)$/.test(R.st)) return;' ''
# NM15 送出前沒有經過數字那一關(r47_num_wired)
k ws.js $'    if (kind === \'seat\' && numGo(S.mode, typed)) return;\n' ''
# NM16 打字時那一行不更新(r47_num_wired)
k ws.js $'if (document.getElementById(\'numh\')) numPaint(e.target.value);' ''
# NM17 收起來的題無聲消失(r47_ask_shut_said)
k ws.js 'else if (w && S.aslots && !A[w.card]' 'else if (false && S.aslots && !A[w.card]'
# NM18 按了暫不處理的也寫收起來(r47_ask_later_folds)
k ws.js '&& !S.dismissed.has(w.card)) { const i' ') { const i'
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r47-num-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r47-num-b58db: 全咬"
