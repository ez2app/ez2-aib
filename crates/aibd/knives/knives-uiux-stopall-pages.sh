#!/usr/bin/env bash
# aib-knives: os=any
# 紅框 ✕「全部關閉」(uiux，只改頁面):錨 r40/r40-stop.js、r40-i18n.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# USA1 按 ✕ 沒有先問，直接關 (uiux_stopall_asks_first)
k r40/r40-stop.js "redraw(); paint(); focNo();" "redraw(); paint(); focNo(); allGo();"
# USA2 游標停在「全部關閉」，不是「取消」 (uiux_stopall_asks_first)
k r40/r40-stop.js "redraw(); paint(); focNo();" "redraw(); paint(); document.querySelector('#over [data-r40allgo]').focus();"
# USA3 沒說關了不能再啟動 (uiux_stopall_says_what_happens)
k r40/r40-stop.js "<p><b>關掉就開不回來，</b><span>要找同一位得另開一席。</span></p>" ""
# USA4 第七位以後的看不到 (uiux_stopall_rest_can_be_seen)
k r40/r40-stop.js "if (AL) { AL.more = true; paint(); focNo(); } return;" "return;"
# USA5 名字當成 HTML 畫 (uiux_stopall_names_escaped)
k r40/r40-stop.js "\">\${esc(s.name)}</b> <span class=\"dim num\">" "\">\${s.name}</b> <span class=\"dim num\">"
# USA6 按取消，窗沒有收起來 (uiux_stopall_cancel_changes_nothing)
k r40/r40-stop.js "AL = null; open = false; const box = document.getElementById('over');" "AL = null; open = false; const box = null;"
# USA7 沒停乾淨、在排隊的，輪到它還是送 (uiux_stopall_only_still_stopped)
k r40/r40-stop.js "if (s) return still(s) ? 'still' : 'wet';" "if (s) return 'still';"
# USA8 按下確定沒有重讀 (uiux_stopall_only_still_stopped)
k r40/r40-stop.js "Object.assign(me, { k: 'run', bad: [], i: 0, m: list.length," "const load = async () => 0; Object.assign(me, { k: 'run', bad: [], i: 0, m: list.length,"
# USA9 還沒停乾淨的也關 (uiux_stopall_only_still_stopped)
k r40/r40-stop.js "!!s && !s.dirty && run(s.code).k === 'off'" "!!s && ['off', 'dirty'].includes(run(s.code).k)"
# USA10 停止中的也關 (uiux_stopall_only_still_stopped)
k r40/r40-stop.js "&& run(s.code).k === 'off' && !queued" "&& !queued"
# USA11 在排隊的也關 (uiux_stopall_busy_not_listed)
k r40/r40-stop.js "run(s.code).k === 'off' && !queued(s.code), focNo" "run(s.code).k === 'off', focNo"
# USA12 窗開著才停下來的也一起關 (uiux_stopall_only_still_stopped)
k r40/r40-stop.js "    for (const s of list) {" "    for (const s of L.slice()) {"
# USA13 不等上一位就送下一位 (uiux_stopall_one_at_a_time)
k r40/r40-stop.js "try { await window.r40owner.act('seat_archive', { seat_id: s.id, idem_key: 'r40all-'" "try { window.r40owner.act('seat_archive', { seat_id: s.id, idem_key: 'r40all-'"
# USA14 只有送第一位之前才看它還關著沒 (uiux_stopall_restarted_meanwhile)
k r40/r40-stop.js "const w = what(s.id, s.code); if (w !== 'still') { me.i++;" "const w = me.n ? 'still' : what(s.id, s.code); if (w !== 'still') { me.i++;"
# USA15 按了停下來還繼續送 (uiux_stopall_can_be_halted)
k r40/r40-stop.js "if (me.halt) { me.bad.push({ s, say: '還沒送' }); continue; }" ""
# USA16 停下來以後，沒送的那幾位不見 (uiux_stopall_can_be_halted)
k r40/r40-stop.js "if (me.halt) { me.bad.push({ s, say: '還沒送' }); continue; }" "if (me.halt) continue;"
# USA17 沒關成的不寫原因 (uiux_stopall_failed_with_reason)
k r40/r40-stop.js "<small>\${esc(x.say)}</small></li>" "</li>"
# USA18 沒關成的沒有「再試一次」 (uiux_stopall_failed_with_reason)
k r40/r40-stop.js " + (nb ? btn('r40allgo', '再試一次', ' g') : '')" ""
# USA19 沒關成，紅框先拿掉 (uiux_stopall_offline_stops)
k r40/r40-stop.js "catch (e) { const c = (e && e.code) || '', said =" "catch (e) { closed(s); const c = (e && e.code) || '', said ="
# USA20 連不上還一位一位送 (uiux_stopall_offline_stops)
k r40/r40-stop.js " || (!c && !(e && e.status))) me.halt = true;" ") me.halt = true;"
# USA21 送到一半再按一次，又從頭送 (uiux_stopall_nobody_twice)
k r40/r40-stop.js "if (!me || busy || !(me.k === 'ask' || me.k === 'end')" "if (!me"
# USA22 「先不提醒」沒有記下是哪幾位 (uiux_stopall_not_now_as_before)
k r40/r40-stop.js "if (AL) shut(); fSave({ ...F, quiet: L.map((x) => x.code) });" "if (AL) shut(); fSave({ ...F });"
# USA23 「先不提醒」不收窗 (uiux_stopall_not_now_as_before)
k r40/r40-stop.js "if (AL) shut(); fSave(" "fSave("
# USA24 打開時讀不到，拿舊名單來關 (uiux_stopall_unread_is_not_empty)
k r40/r40-stop.js "me.unread = !ok; me.L = ok ? L.filter(still) : [];" "me.L = L.filter(still);"
# USA25 確定那一刻讀不到還照送 (uiux_stopall_unread_is_not_empty)
k r40/r40-stop.js "if (!ok) { busy = ''; Object.assign(me, end ? { k: 'end', bad: was, off: true } : { k: 'ask', unread: true, L: [] }); paint(); focNo(); return; }" ""
# USA26 真的沒有了還問要不要關 (uiux_stopall_nothing_to_close)
k r40/r40-stop.js "else if (a.k === 'ask' && !a.L.length) {" "else if (false) {"
# USA27 背景重讀把游標弄丟 (uiux_stopall_focus_kept)
k r40/r40-stop.js "[data-\${k.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase())}]\`); if (b) b.focus(); return; }" "[data-\${k.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase())}]\`); return; }"
# USA28 讀名單的那一支不把名單交回去 (uiux_stopall_load_gives_the_list)
k r40/r40-stop.js "return ss && ss.sessions;" "return 0;"
# USA29 英文少一句 (uiux_stopall_four_lang)
k r40/r40-i18n.js "    '還沒送': ['Not sent yet'," "    '還沒送出': ['Not sent yet',"
# USA30 進度那一句換語言時不換 (uiux_stopall_four_lang)
k r40/r40-i18n.js "['關閉中… {n} / {m}'," "['關閉中: {n} / {m}',"
# USA31 再試一次時讀不到，把沒關成的名字丟掉 (uiux_stopall_retry_unread_keeps_result)
k r40/r40-stop.js "end ? { k: 'end', bad: was, off: true } : { k: 'ask'" "end ? { k: 'end', bad: [], off: true } : { k: 'ask'"
# USA32 別的分頁關掉的，說成自己又開起來 (uiux_stopall_closed_elsewhere_is_not_restarted)
k r40/r40-stop.js "(k === 'on' || k === 'wait') ? 'up' : 'gone'; };" "true ? 'up' : 'gone'; };"
# USA33 沒動的是誰沒寫 (uiux_stopall_skipped_are_named)
k r40/r40-stop.js "+ who(a.up, '自己又開起來了，沒有動：')" "+ (a.up.length ? '自己又開起來了，沒有動：' : '')"
# USA34 再試一次換了一把 idem_key (uiux_stopall_retry_same_key)
k r40/r40-stop.js "me.t0 = me.t0 || Date.now().toString(36);" "me.t0 = Date.now().toString(36);"
# USA35 連按兩下，第二下就停掉 (uiux_stopall_double_click_does_not_halt)
k r40/r40-stop.js "if (!(AL && AL.k === 'run' && e.detail > 1)) shut();" "shut();"
# USA36 按了取消本人驗證，還一位一位問 (uiux_stopall_stops_asking_after_no)
k r40/r40-stop.js "if (/^finger_/.test(c) || STOPS" "if (STOPS"
# USA37 名單攤開後，背景重讀又收起來 (uiux_stopall_list_stays_open)
k r40/r40-stop.js "if (AL) { AL.more = true; paint(); focNo(); }" "if (AL) { AL.more = true; paint(); focNo(); AL.more = false; }"
# USA38 晚回來的舊清單，把關掉的又放回紅框 (uiux_stopall_late_read_is_old)
k r40/r40-stop.js ".filter((s) => !ARCH.has(s.id));" ";"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-stopall-pages: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-stopall-pages: 全咬"
