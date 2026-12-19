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
k ws.js 'return odd || (amb && picks.length) ? {' 'return amb && picks.length ? {'
# NM8 清單跟選項一樣也停下來(r47_num_same_list_ok)
k ws.js $'L.join(\'\\n\') !== q.own.map(numBare).join(\'\\n\')' 'true'
# NM9 全形的清單沒認到(r47_num_list_shapes)
k ws.js '.exec(numHalf(l)); if (!w) return m;' '.exec(l); if (!w) return m;'
# NM10 沒有的號碼不說(r47_num_none)
k ws.js $'{ key: \'none|\' + card, msg: \'numnone\' }' 'null'
# NM11 題目換了還照舊那句送(r47_num_redraw_not_sent)
k ws.js $'if ((N ? N.key : \'\') !== was || (N && S.num.re)) { numPaint(typed); return true; }' 'if (false) { numPaint(typed); return true; }'
# NM12 照原字送出沒用(r47_num_raw)
k ws.js 'if (raw || !numD(typed)) return false;' 'if (!numD(typed)) return false;'
# NM13 連打兩次 1,第二次不說(r47_num_unsure_words)
k ws.js 'return u ? {' 'return false ? {'
# NM14 沒送成也清掉打的字(r47_num_refused_keeps_text)
k ws.js 'if (!R || R.text !== say || !/^(done|late)$/.test(R.st)) return;' ''
# NM15 送出前沒有經過數字那一關(r47_num_wired)
k ws.js $'    if (kind === \'seat\' && numGo(S.mode, typed, code === \'raw\')) return;\n' ''
# NM16 打字時那一行不更新(r47_num_wired)
k ws.js $'if (document.getElementById(\'numh\')) numPaint(e.target.value);' ''
# NM17 收起來的題無聲消失(r47_ask_shut_said)
k ws.js 'else if (w && S.aslots && !A[w.card]' 'else if (false && S.aslots && !A[w.card]'
# NM18 按了暫不處理的也寫收起來(r47_ask_shut_not_for_later)
k ws.js '&& !S.dismissed.has(w.card) && (nowOf(' '&& (nowOf('
# NM19 標題的清單沒認到(r47_num_list_shapes)
k ws.js '(?:#{1,6}\s+)?(?:[-*+\u2022]\s+)?' '(?:[-*+\u2022]\s+)?'
# NM20 表格的清單沒認到(r47_num_list_shapes)
k ws.js '(?:\|\s*)?(?:\[[ xX]\]' '(?:\[[ xX]\]'
# NM21 圈號沒認到(r47_num_list_shapes)
k ws.js '.replace(/[\u2460-\u2468]/, (c) => c.charCodeAt(0) - 0x245F + ' '.replace(/[\u2469]/, (c) => c.charCodeAt(0) - 0x245F + '
# NM22 方案 1: 沒認到(r47_num_list_shapes)
k ws.js 'return x.n ? Object.assign(x, { lab }) : m;' 'return m;'
# NM23 「1 個檔改了」也當清單(r47_num_not_a_list)
k ws.js 'return L.filter((c) => !c.weak || c.length > 1);' 'return L;'
# NM24 選項自己是數字，照樣猜(r47_num_number_options)
k ws.js 'amb = own.some(([n, , i]) => n && n !== i + 1);' 'amb = false;'
# NM25 選項已經有號碼又加一次(r47_num_no_double)
k ws.js 'numLead(o).sep === i + 1 ? o :' 'false ? o :'
# NM26 重畫換掉的那一句，第一下 Enter 就送(r47_num_redraw_not_sent)
k ws.js '|| (N && S.num.re)' ''
# NM27 不確定有沒有送到卻說選過了(r47_num_unsure_words)
k ws.js $'A[u].st === \'unsure\' ?' 'false ?'
# NM28 卡還沒跟上就閃「收起來了」(r47_ask_shut_no_flash)
k ws.js $'&& (nowOf(s.seat_id) || {}).state !== \'decide\') {' ') {'
# NM29 方案一 的中文數字沒認到(r47_num_list_shapes)
k ws.js $'(c) => NUM_ZH.indexOf(c) + 1 + \' \')' '(c) => c)'
# NM30 標題只有號碼、後面沒字就不算(r47_num_list_shapes)
k ws.js 'if (!m.n || (!m.rest && !sure)) continue;' 'if (!m.n || !m.rest) continue;'
# NM31 選項叫「方案二、方案三」照樣猜(r47_num_label_options)
k ws.js 'numLead(x).n ? numLead(x) : numHead(x);' 'numLead(x);'
# NM32 金底鈕滑鼠移上去字變淡、看不清(r47_gold_button_hover_readable)
k ws.css '.k.g:hover{color:var(--gold-ink)}' ''
# NM33 深色畫面的捲軸是白的(r47_scrollbar_not_white)
k ws.css ':root{scrollbar-color:var(--dim) transparent}' ''
# NM34 「照原字送出」先停下來後留到下一次(r47_num_raw_once)
k ws.js '    CT.sentHist = null; // afb95 L1:快捷' $'    if (code === \'raw\') S.numRaw = true; if (S.numRaw) code = \'raw\'; CT.sentHist = null; // afb95 L1:快捷'
# NM35 按了「照原字送出」還是走那一顆(r47_num_raw_once)
k ws.js $'numGo(S.mode, typed, code === \'raw\')) return;' 'numGo(S.mode, typed)) return;'
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r47-num-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r47-num-b58db: 全咬"
