#!/usr/bin/env bash
# aib-knives: os=any
# 派工單(uiux 3，只改頁面):錨 r40/r40-dispatch.js、r40-data.js、r40-i18n.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# UD1 沒選人也能按(uiux_dispatch_pick_someone_first)
k r40/r40-dispatch.js 'if (!N) return no('\''先點一位 AI'\'');' ""
# UD2 紅框還在也能按(uiux_dispatch_red_box_greys_button)
k r40/r40-dispatch.js "if (V.some((v) => v.stop)) return no('先處理上面紅框那一項');" ""
# UD3 次數用完還能按(uiux_dispatch_finger_limit_says_when)
k r40/r40-dispatch.js "if (fg && lim) return no(" "if (false) return no("
# UD4 沒寫字的那一位不說(uiux_dispatch_says_who_has_no_text)
k r40/r40-dispatch.js "miss = h && N > 1 ?" "miss = false ?"
# UD5 讀不到上次的權限卻給沙盒(uiux_dispatch_unreadable_mode_is_discuss)
k r40/r40-dispatch.js 'if (!first && !NM[x.mode]) return { m: '\''safe'\'', why: '\''unread'\'' };' 'if (!first && !NM[x.mode]) return { m: '\''work'\'', why: '\'''\'' };'
# UD6 這台能不能開沙盒讀不到，當成可以(uiux_dispatch_unreadable_mode_is_discuss)
k r40/r40-dispatch.js 'if (first && M.unk && !M.work) return { m: '\''safe'\'', why: '\''unk'\'' };' ""
# UD7 Windows 先選沙盒(uiux_dispatch_windows_default_discuss)
k r40/r40-dispatch.js "if (os === 'win') out.work = NO.win;" ""
# UD8 開關沒開的電腦先選沙盒(uiux_dispatch_needs_switch_discuss)
k r40/r40-dispatch.js "out.work = out.dgrs = NO.needs_switch; } else" "out.dgrs = NO.needs_switch; } else"
# UD9 管主機的那一席也算上次(uiux_dispatch_default_is_last_or_sandbox)
k r40/r40-dispatch.js 'first = !x || x.mode === '\''host'\'' || x.mode === '\''site'\'';' 'first = !x;'
# UD10 不是 Claude 也能選完全權限(uiux_dispatch_full_permission_claude_only)
k r40/r40-dispatch.js 'if (k === '\''dgrs'\'' && brand !== '\''claude'\'') return '\''claude'\'';' ""
# UD11 能力表寫了不看(uiux_dispatch_reads_open_modes)
k r40/r40-dispatch.js "x && x.open === true ? '' : NO[x && x.why]" "true ? '' : NO[x && x.why]"
# UD12 像密碼的那一行也留在分頁(uiux_dispatch_draft_drops_secrets)
k r40/r40-dispatch.js "if (SECRETISH.test(l)) { n++; return false; }" ""
# UD13 第一句改走共同對話(uiux_dispatch_only_seat_input)
k r40/r40-dispatch.js "await dep.act({ type: 'seat_input', seat_id: j.sid," "await dep.act({ type: 'thread_send', seat_id: j.sid,"
# UD14 對不上是哪一席照樣送(uiux_dispatch_wrong_seat_not_sent)
k r40/r40-dispatch.js 'if (!mine(j)) {' "if (false) {"
# UD15 分開寫的都收到同一句(uiux_dispatch_each_gets_its_own)
k r40/r40-dispatch.js 'const t = own(u, n) ? X.each[u] || '"'"''"'"' : X.txt; return' 'const t = own(u, n) ? X.each[picks()[0].u] || '"'"''"'"' : X.txt; return'
# UD16 斷線就自己重送(uiux_dispatch_cut_not_resent)
k r40/r40-dispatch.js "{ j.st = 'unsure'; dep.later(LOOK, () => look(j)); return; }" "{ j.st = 'wait'; dep.later(LOOK, () => send(j)); return; }"
# UD17 再送一次不先查紀錄(uiux_dispatch_cut_not_resent)
k r40/r40-dispatch.js 'if (j.st === '\''unsure'\'') { const r = await look(j); if (r === true || j.st !== '\''unsure'\'') return; }' ""
# UD18 再送一次換一把(uiux_dispatch_resend_only_when_you_say)
k r40/r40-dispatch.js 'j.st = '"'"'wait'"'"'; j.tries = 0; j.tm = null; j.why = '"'"''"'"'; await send(j);' 'j.st = '"'"'wait'"'"'; j.tries = 0; j.tm = null; j.why = '"'"''"'"'; j.key += '"'"'b'"'"'; await send(j);'
# UD19 還不能收字就當成被拒(uiux_dispatch_retry_same_key)
k r40/r40-dispatch.js "'seat_starting', " ""
# UD20 排隊中就送(uiux_dispatch_queue_waits_then_once)
k r40/r40-dispatch.js "if (x.state === 'running') send(j);" "if (true) send(j);"
# UD21 送到了還留在等的那一排，下次又送(uiux_dispatch_queue_waits_then_once)
k r40/r40-dispatch.js "j.st = 'sent'; done(j); } catch" "j.st = 'wait'; } catch"
# UD22 開著的那一位，點了卻另開一席(uiux_dispatch_tap_uses_open_seat)
k r40/r40-dispatch.js "else if (on) pickSeat(a, on.id); else" "else"
# UD23 失敗就把字清掉(uiux_dispatch_not_logged_in)
k r40/r40-dispatch.js 'X.txt = same ? B[0].text : '"'"''"'"';' 'X.txt = '"'"''"'"';'
# UD24 被擋的權限又先選它(uiux_dispatch_blocked_mode_back_to_discuss)
k r40/r40-dispatch.js "X.no[j.md || 'dgrs'] = true;" ";"
# UD25 沒有確認就要重新配對的沒有按鈕(uiux_dispatch_pair_again_button)
k r40/r40-dispatch.js 'j.pair = PAIR.test(c);' 'j.pair = false;'
# UD26 aibd 沒說也寫會帶總結(uiux_dispatch_carry_only_what_is_known)
k r40/r40-dispatch.js "d && typeof d === 'object' && d.sent === true ? { skip: d.skip === true } : null" "({ skip: true })"
# UD27 進階少了品牌(uiux_dispatch_more_keeps_every_field)
k r40/r40-dispatch.js "F = ['pj', 'seat', 'brand', 'model', 'brain', 'role'];" "F = ['pj', 'seat', 'model', 'brain', 'role'];"
# UD28 重新整理字不見(uiux_dispatch_draft_back_after_reload)
k r40/r40-dispatch.js "X.txt = str(o.txt); for" "return; for"
# UD29 沒開起來的卡沒有你寫的字(uiux_dispatch_session_error_card)
k r40/r40-dispatch.js '<p>${esc(say40(String(o.err || '\'''\'')))}</p>${q(j.text)}' '<p>${esc(say40(String(o.err || '\'''\'')))}</p>'
# UD30 開席斷線當成沒有開成(uiux_dispatch_lost_open_same_key)
k r40/r40-data.js "{ e.lost = true; row1.lost = true; row1.ik = ik; }" "{ }"
# UD31 再問一次換了內容(uiux_dispatch_lost_open_same_key)
k r40/r40-data.js "body: (was && was.lost && was.job && was.body) || null," "body: null,"
# UD32 完全權限不經本人驗證(uiux_dispatch_full_permission_needs_ticket)
k r40/r40-data.js ": newAsk ? openAsk(k, a, body()) :" ": false ? 0 :"
# UD33 排隊的那一席開始了沒人說(uiux_dispatch_shell_hooks)
k r40/r40-data.js "if (window.r40dispatch) window.r40dispatch.sess(L);" ""
# UD34 新的一句沒有四種語言(uiux_dispatch_four_languages)
k r40/r40-i18n.js "    '先點一位 AI': [" "    '先點一位AI': ["
# UD35 派工單沒寫人格送到哪家公司(uiux_dispatch_says_where_it_goes)
k r40/r40-dispatch.js "(window.r40data && window.r40data.goes ? window.r40data.goes(a) : '')" "('')"
# UD36 正在寫別張時被擋的那一位直接塞進來(uiux_dispatch_refused_words_stay_theirs)
k r40/r40-dispatch.js 'else if (!hold) open('"'"'keep'"'"');' 'else if (true) open('"'"'keep'"'"');'
# UD37 併進來時不先抄給已經選好的(uiux_dispatch_merge_copies_first)
k r40/r40-dispatch.js 'for (const [u, o, t] of L) if (!o && t) X.each[u] = t;' ''
# UD38 只選一位時送出的不是他自己那一份(uiux_dispatch_shown_words_are_sent_rest_kept)
k r40/r40-dispatch.js '(n === 1 && (!!(X.each[u] || '"'"''"'"').trim() || X.box === u))' false
# UD39 沒交出去的字跟著清掉(uiux_dispatch_shown_words_are_sent_rest_kept)
k r40/r40-dispatch.js 'split: rest.length > 0, txt: txt.trim() ? txt : '"'"''"'"' });' '});'
# UD40 上鎖時還畫派工單(uiux_dispatch_nothing_over_the_lock)
k r40/r40-dispatch.js 'if (S.locked) { PEND.form = true; return; }' ''
# UD41 解鎖後不補(uiux_dispatch_nothing_over_the_lock)
k r40/r40-dispatch.js 'const r = d0.apply(this, arguments); woke(); return r;' 'return d0.apply(this, arguments);'
# UD42 外框清空了卡還記著開著(uiux_dispatch_nothing_over_the_lock)
k r40/r40-dispatch.js 'if (X.card && !(o && o.querySelector('"'"'.r40dpc'"'"'))) X.card = null;' ''
# UD43 模型沒換成照樣送第一句(uiux_dispatch_model_not_changed_not_sent)
k r40/r40-data.js 'if (!(dp && dp.unswapped && dp.unswapped(a, e, why)) && e && e.busy) S.as.add(a.u);' 'if (dp && dp.swapped) dp.swapped(a);'
# UD44 接回來但模型沒換成照樣送(uiux_dispatch_model_not_changed_not_sent)
k r40/r40-dispatch.js 'if (r && r.modelBad) { j.say = r.model; settle(j, '"'"'back'"'"'); return false; }' ''
# UD45 先不開，選過的權限又回來(uiux_dispatch_cancelled_permission_forgotten)
k r40/r40-dispatch.js 'if (!X.keep) { X.md = {}; X.tp = {}; X.tr = {}; X.repo = {}; X.dig = {}; }' ''
# UD46 按登入回來，選好的不見(uiux_dispatch_login_keeps_choice)
k r40/r40-dispatch.js 'X.nl = {}; X.ql = {}; X.keep = true;' 'X.nl = {}; X.ql = {};'
# UD47 正在選字就換掉那一格(uiux_dispatch_repaint_waits_for_typing)
k r40/r40-dispatch.js 'if (COMP && isUp() && box.contains(COMP)) { LATE = true; return; }' ''
# UD48 額度恢復了還寫用完(uiux_dispatch_blocks_lifted_when_fresh)
k r40/r40-dispatch.js 'if (r && r.full === false) delete X.ql[b];' ''
# UD49 這台可以開了還說不能選(uiux_dispatch_blocks_lifted_when_fresh)
k r40/r40-dispatch.js 'if (!m[k]) delete X.no[k];' ';'
# UD50 sessions 叫起來的也算次數(uiux_dispatch_one_timer_per_sentence)
k r40/r40-dispatch.js 'if (timed) j.tries++;' 'j.tries++;'
# UD51 它正在做事還一直試(uiux_dispatch_one_timer_per_sentence)
k r40/r40-dispatch.js 'if (j.q || j.turn) j.tm = null;' 'if (j.q) j.tm = null;'
# UD52 查不到紀錄卻說查到了就不送(uiux_dispatch_unreadable_record_says_twice)
k r40/r40-dispatch.js 'j.blind = r !== true && r !== false;' ''
# UD53 封存的也算上次(uiux_dispatch_archived_is_not_last)
k r40/r40-dispatch.js '(up.length ? up : H.slice())' 'H.slice()'
# UD54 第一句被配對擋下沒有重新配對(uiux_dispatch_first_words_pair_again)
k r40/r40-dispatch.js 'PAIR.test(j.why) ? btn('"'"'pair'"'"', '"'"'重新配對'"'"', '"'"' g'"'"') + btn('"'"'resend'"'"', '"'"'再送一次'"'"', '"'"''"'"', at) : btn(' 'false ? '"'"''"'"' : btn('
# UD55 整台暫停寫不出原因(uiux_dispatch_first_words_pair_again)
k r40/r40-dispatch.js 'halted: '"'"'AIB 現在整台暫停，恢復以後再送一次'"'"', ' ''
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-dispatch: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-dispatch: 全咬"
