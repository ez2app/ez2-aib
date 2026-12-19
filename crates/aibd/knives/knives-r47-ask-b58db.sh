#!/usr/bin/env bash
# aib-knives: os=any
# r47 建議按鈕 A1(b58db 12-19;DESIGN-r47-reply-buttons r6 §3):席用狀態列明寫選項的題目也畫在對話裡;錨 ws.js 的 decideBox / askRec / askHtml / askPut / answer
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫先紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# AK1 對話裡不畫題目(r47_ask_wired)
k ws.js '    askPut(s, rows);' '    void askPut;'
# AK2 題目不跟最新一段話，畫在最前面那一段(r47_ask_under_last_text)
k ws.js 'if (rows[i].rawTx) { last = i; break; }' 'if (rows[i].rawTx) { last = i; }'
# AK3 從題目硬拆的選項也畫進對話(r47_ask_only_written_options)
k ws.js '&& nOpt && got0.length > 1 && nOpt.includes(got0[0]) ? got0 : []' '? got0 : []'
# AK4 不是這一席自己寫的那張卡也畫進對話(r47_ask_only_written_options)
k ws.js 'const ownQ = /^now:/.test(card) && nOpt' 'const ownQ = /^(now|andy):/.test(card) && nOpt'
# AK5 / ! @ # 開頭的選項照樣出鈕(r47_ask_command_option_no_button)
k ws.js 'const askTyped = (O) => O.some((o) => /^\s*[\/!@#]/.test(o));' 'const askTyped = () => false;'
# AK6 送出的當下鈕沒變灰(r47_ask_grey_at_once)
k ws.js 'if (R) render(); // 送出的當下' 'if (false) render(); // 送出的當下'
# AK7 送出中待決那邊還能按(r47_ask_grey_at_once)
k ws.js "off = S.sending || R ? 'disabled' : '';" "off = '';"
# AK8 連按兩下送兩次(r47_ask_one_send)
k ws.js $'  async function answer(seat, card, text) {\n    if (!text || S.sending) return;' $'  async function answer(seat, card, text) {\n    if (!text) return;'
# AK9 按完對話裡就不見，看不到選了哪個(r47_ask_chosen_both_sides)
k ws.js 'if (R.seat !== s.seat_id || k === live || !R.own.length) continue;' 'if (R.seat) continue;'
# AK10 明確被拒也不還原(r47_ask_refused_restores)
k ws.js 'else if (R) delete S.askRec[card];' ''
# AK11 斷線就還原，像沒送過(r47_ask_lost_not_restored)
k ws.js "if (lost) R.st = 'unsure'; else if" "if (lost) delete S.askRec[card]; else if"
# AK12 沒寫原因時不說(r47_ask_why_shown)
k ws.js "q.why ? esc(needW('whyq') + q.why) : esc(needW('nowhy'))" "q.why ? esc(needW('whyq') + q.why) : ''"
# AK13 還在等的題沒有跟著最新一段話往下(r47_ask_second_question)
k ws.js 'const i = R ? (R.at ? rows.findIndex((r) => r.key === R.at) : askWhen(rows, R.ts)) : -1; add.push' "const i = rows.findIndex((r) => r.key === 'k2'); add.push"
# AK14 自己打的答案沒跳脫(r47_ask_own_words)
k ws.js $'${esc(needW(\'yours\'))}${esc(hit)}' $'${esc(needW(\'yours\'))}${hit}'
# AK15 席寫的選項會被四語表換字(r47_ask_under_last_text)
k ws.js ' data-no-t role="group" aria-label="' ' role="group" aria-label="'
# AK16 「再選一次」按了沒事(r47_ask_wired)
k ws.js 'if (!S.sending && S.askRec) delete S.askRec[rd.dataset.askredo];' ''
# AK17 已經回過卻寫成還能按(r47_ask_already)
k ws.js "R.st = 'gone';" 'delete S.askRec[card];'
# AK18 別人先答了，這一頁還打勾(r47_ask_already_no_tick)
k ws.js "hit = R && R.st !== 'gone' && R.st" "hit = R && R.st"
# AK19 新卡號配到舊選項(r47_ask_card_and_line_match)
k ws.js "(!/^now:/.test(card) || card === 'now:' + s.seat_id + ':' + n.updated_at)" "true"
# AK20 在待決按的，對話裡看不到選了哪個(r47_ask_pressed_in_needs_first)
k ws.js ': askWhen(rows, R.ts); if (i >= 0)' ': -1; if (i >= 0)'
# AK21 500 internal 當成明確被拒、把鈕還原(r47_ask_lost_not_restored)
k ws.js "er.code !== 'internal'" "true"
# AK22 指令開頭的選項，待決那邊照樣有鈕(r47_ask_command_option_no_button)
k ws.js '${(typed ? [] : opts).map(' '${opts.map('
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r47-ask-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r47-ask-b58db: 全咬"
