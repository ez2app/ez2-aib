#!/usr/bin/env bash
# aib-knives: os=any
# r47 暫時提權頁面(b58db 12-19;DESIGN-r47-talk-perm-page r3 二、五 P2)與五種提醒卡的翻譯;錨 r40-lift.js / ws.js / r40-i18n.js / chat.html
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫先紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# LF1 理由裡的雙向控制字留著(r47_lf_reason_as_text)
k r40/r40-lift.js '\u202A-\u202E' ''
# LF2 理由不跳脫,當成網頁(r47_lf_reason_as_text)
k r40/r40-lift.js 'class="lfw">${esc(long && !open ? cut + '"'…'"' : w)}<' 'class="lfw">${long && !open ? cut + '"'…'"' : w}<'
# LF3 永久跟其他的排在一起(r47_lf_buttons_alike)
k r40/r40-lift.js '<div class="dopt lfk">' '<div class="lfk">'
# LF4 席名不只三位(r47_lf_letters_three_names)
k r40/r40-lift.js 'F.slice(0, 3)' 'F.slice(0, 9)'
# LF5 收起來的理由沒說還有(r47_lf_long_reason_says_so)
k r40/r40-lift.js "tr(C, open ? 'less' : 'more')" "''"
# LF6 等本人確認時還能再按(r47_lf_both_lock)
k r40/r40-lift.js 'set(id, word, { lock: true });' 'set(id, word, {});'
# LF7 回了成、清單還沒換就把鈕還回去(r47_lf_ok_still_asked)
k r40/r40-lift.js "return settle(yes, false, 15000);" "set(id, yes, {}); await load(); return;"
# LF8 取消寫成別的(r47_lf_cancel_unchanged)
k r40/r40-lift.js "if (notYou(c)) set(id, 'notYou', { bad: true });" "if (false) return;"
# LF9 斷線當成沒做成(r47_lf_lost_not_failed)
k r40/r40-lift.js 'else if (lost(e)) return settle(' 'else if (false) return settle('
# LF10 單子到期後不說結果(r47_lf_lost_then_told)
k r40/r40-lift.js "set(id, good ? 'notDone' : 'unread', { bad: true, done });" 'void good;'
# LF11 看到成了還掛著(r47_lf_waiting_top)
k r40/r40-lift.js '(P.done && P.done()) ||' '(false) ||'
# LF12 今天太晚不灰「今天」(r47_lf_today_too_late)
k r40/r40-lift.js "(h === 'today' && !!day)" 'false'
# LF13 沒給時刻還是去問人(r47_lf_no_at_not_sent)
k r40/r40-lift.js 'if (f.at == null) throw' 'if (false) throw'
# LF14 舊的那張卡還能送(r47_lf_old_card_not_sent)
k r40/r40-lift.js "if (!r || r.state !== 'asked' || r.seat_id !== seat || !D.offered || !['work', 'dgrs'].includes(r.to)) { load(); return true; }" ''
# LF15 沒打開本人確認也能按(r47_lf_not_offered)
k r40/r40-lift.js 'noGo = off || !C.offered ||' 'noGo = off ||'
# LF16 它在忙,按收回不問就送(r47_lf_busy_two)
k r40/r40-lift.js "if (k === 'back' && X.busy(seat))" 'if (false)'
# LF17 說好做完這步收,畫面還寫原本的時刻(r47_lf_back_by)
k r40/r40-lift.js 'by = Number(x.back_by) > 0;' 'by = false;'
# LF18 馬上停沒有帶 now(r47_lf_back_now)
k r40/r40-lift.js "k === 'backnow' ? { now: true } : {}" '{}'
# LF19 存不進去當成不確定(r47_lf_back_500_is_no)
k r40/r40-lift.js "else if (!end && e.status === 500 && c === 'internal')" 'else if (false)'
# LF20 沒確認停掉的沒排最上(r47_lf_unstopped_first)
k r40/r40-lift.js $'    for (const r of R) if (r.state === \'unstopped\') one(r, stopHtml(C, r));\n    for (const r of R) if (r.state === \'asked\') one(r, askCard(C, r));' $'    for (const r of R) if (r.state === \'asked\') one(r, askCard(C, r));\n    for (const r of R) if (r.state === \'unstopped\') one(r, stopHtml(C, r));'
# LF21 不認得的狀態也給鈕(r47_lf_unknown_state_no_button)
k r40/r40-lift.js '${esc(plain(r.state).slice(0, 60))}</div></div>`)' '${esc(plain(r.state).slice(0, 60))}</div><button></button></div>`)'
# LF22 那一席又在跑了還說沒開成(r47_lf_running_again)
k r40/r40-lift.js '!C.run(r.seat_id) && ' ''
# LF23 開頁自己跳確認窗(r47_lf_carried_asks_first)
k r40/r40-lift.js 'X.act(LIST, {}).then(ok, no)' "carried('', () => X.act(LIST, {})).then(ok, no)"
# LF24 正在讀又有人要讀,丟掉(r47_lf_reread)
k r40/r40-lift.js 'if (reading) { again = true; return reading; }' 'if (reading) return reading;'
# LF25 讀不到就把卡收掉(r47_lf_keeps_last)
k r40/r40-lift.js 'else if (e && (e.status === 403 || e.status === 404)) D =' 'else D ='
# LF26 少一種語言(r47_lf_four_languages)
k r40/r40-lift.js "drop: ['不要了', 'Never mind', 'やめる', '취소']" "drop: ['不要了', 'Never mind', 'やめる', '不要了']"
# LF27 aibd 的動作清單還沒讀到就開始(r47_lf_old_aibd_nothing)
k ws.js "if (!S.lift && hasAct('perm_raise_list') === true)" 'if (!S.lift)'
# LF28 卡放到整段最後面,不在最後一句話下面(r47_lf_under_last_text)
k ws.js 'while (i >= 0 && !rows[i].rawTx) i--;' ''
# LF29 排在一般題目下面(r47_lf_need_order)
k ws.js '    if (lf) L.push(...lf.first);' ''
# LF30 最近沒成的也算進件數(r47_lf_need_order)
k ws.js 'n = L.filter((c) => !c.quiet).length' 'n = L.length'
# LF31 事件名單沒有這一種(perf_worktree_types_cover_loop)
k ws.js "concat(['seat.perm.raise', " 'concat(['
# LF32 斷線接回來不重讀(r47_lf_events)
k ws.js "      if (PUSH.up && typeof liftRead === 'function') liftRead();" ''
# LF33 按了沒反應(r47_lf_wired)
k ws.js "if (L && !lf.disabled) L.press(" 'if (false) L.press('
# LF34 提醒卡的時刻沒有翻(r47_tl_cards_lang)
k r40/r40-i18n.js "    ['{n}/{m} {x} 點(UTC)', " "    ['{n}/{m} {x} 點(XX)', "
# LF35 提醒卡少一句(r47_tl_cards_lang)
k r40/r40-i18n.js "    '用量重置後自動繼續': " "    '用量重置後自動': "
# LF36 說了沒有成之後就不再看有沒有成(r47_lf_late_success)
k r40/r40-lift.js "'unread', { bad: true, done });" "'unread', { bad: true });"
# LF37 形狀不對的回答當成一筆都沒有(r47_lf_odd_shape_unread)
k r40/r40-lift.js " && Array.isArray(r.raises) && Array.isArray(r.lately) && (r.kept === undefined || Array.isArray(r.kept))" ''
# LF38 目標是管理也給時間鈕(r47_lf_other_target)
k r40/r40-lift.js ' || !C.offered || !can' ' || !C.offered'
# LF39 讀不到時不說可能還開著(r47_lf_blind_says_so)
k r40/r40-lift.js '{ unread: true, blind: heldIds() }' '{}'
# LF40 退回舊版後舊卡留著(r47_lf_rolled_back)
k ws.js "    if (hasAct('perm_raise_list') === false) S.lift = null;" ''
# LF41 收回時舊程式沒停掉,還叫人再按一次(r47_lf_back_unstopped)
k r40/r40-lift.js "|| h.state === 'unstopped' ||" '||'
# LF42 剛按過不同意,畫面印代碼(r47_lf_cooling_in_words)
k r40/r40-lift.js 'e_pair_touch_cooling:' 'e_pair_touch_x:'
# LF43 開起來過,後來人自己停掉,又說沒有重開成功(r47_lf_came_back)
k r40/r40-lift.js ' && !cameBack(C, r) &&' ' &&'
# LF44 舊的那一段還在清單上就當成開起來了(r47_lf_came_back)
k r40/r40-lift.js 'Number(C.since(r.seat_id)) > Number(r.over_at) * 1000' 'true'
# LF45 權限頁用自己算的模式,不看 aibd 回的(r47_perm_says_what_aibd_did)
k r40/r40-perm.js 'const got = r && MODE[r.mode] ? r.mode : to;' 'const got = to;'
# LF46 一起關掉的不照 aibd 回的(r47_perm_says_what_aibd_did)
k r40/r40-perm.js "if (!want && r && r.items && typeof r.items === 'object') dropN" 'if (false) dropN'
# LF47 再降下來不說為什麼(r47_perm_says_why_lower)
k r40/r40-perm.js 'if (r && r.lowered_further) return' 'if (false) return'
# LF48 停著的窗少一個原因(r47_stop_folder_four_languages)
k r40/r40-stop.js 'work_cwd_unread:' 'work_cwd_x:'
# LF49 經典版的重開原因表不認得(r47_ws_folder_four_languages)
k ws.js '(work_cwd_outside_root|work_cwd_unread|work_cwd_gone|seat_not_read|codex_work_own_folder)$/.test(r)' '(work_cwd_x)$/.test(r)'
# LF50 讀不到也寫成再按一樣不會成(r47_ws_folder_again)
k ws.js "'pair_touch_busy', 'work_cwd_unread']" "'pair_touch_busy']"
# LF51 提權卡沒有這個原因的字(r47_lf_folder_words)
k r40/r40-lift.js 'e_work_cwd_outside_root:' 'e_work_cwd_x:'
# LF52 少一列還當成讀到了(r47_lf_missing_row_is_unread)
k r40/r40-lift.js ' && whole(r.raises) && whole(r.kept) ?' ' ?'
# LF53 回 500 之後收成了,那句沒收掉(r47_lf_500_then_done)
k r40/r40-lift.js "set(id, 'notDone', { bad: true, done }); // 不用確認單" "set(id, 'notDone', { bad: true }); // 不用確認單"
# LF54 換品牌的表少「資料夾不在」(r47_brand_folder_four_languages)
k r40/r40-brand.js 'work_cwd_gone:' 'work_cwd_x:'
# LF55 權限頁不認得「剛才讀不到紀錄」(r47_perm_folder_four_languages)
k r40/r40-perm.js 'seat_not_read:' 'seat_not_x:'
# LF56 經典版「剛才讀不到紀錄」不說可以再按(r47_ws_folder_again)
k ws.js "'pair_touch_limited', 'seat_not_read'," "'pair_touch_limited',"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r47-lift-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r47-lift-b58db: 全咬"
