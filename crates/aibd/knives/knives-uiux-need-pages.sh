#!/usr/bin/env bash
# aib-knives: os=any
# 待決收齊(uiux 5A，只改頁面):錨 r40/r40-need.js、r40-chat-data.js、r40-consent.js、r40-data.js、r40-i18n.js、shell.js、ws.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# UN1 讀不到當成 0(uiux_need_unread_is_not_zero)
k r40/r40-need.js "(n ? n + (unread ? '+' : '') : unread ? '?' : '')" "(n ? String(n) : '')"
# UN2 待決那一塊讀不到，照樣說沒有事(uiux_need_unread_said)
k ws.js "if (rv.bad) un.push('council');" ""
# UN3 卡槽一次讀不到，當成都沒事(uiux_need_slots_lost_is_unread)
k ws.js "else if (S.needSl) un.push('decide');" ""
# UN4 同一件算兩次:影響兩位的，收起的分類加兩次(uiux_need_counts_once)
k r40/r40-need.js "x.seats.some((s) => W.includes(s)) ? (x.n == null ? 1 : x.n) : 0" "true ? x.seats.filter((s) => !W || W.includes(s)).length : 0"
# UN5 同一席「登入過期」又一張「出錯」(uiux_need_one_per_matter)
k r40/r40-need.js "if (stop.has(s)) return false; " ""
# UN6 兩位同一個帳號出兩張登入(uiux_need_login_per_account)
k ws.js "acct: acct || pv, pv });" "pv });"
# UN7 有期限的沒有排在最上面(uiux_need_order)
k r40/r40-need.js "(b.deadline > 0) - (a.deadline > 0) || a.deadline - b.deadline || " ""
# UN8 有 aibd 的清單，今天就有的卡卻不見了(uiux_need_from_aibd)
k r40/r40-need.js "un.includes(c.kind) || !AIBD.includes(c.kind)" "un.includes(c.kind)"
# UN9 aibd 說那一種讀不到，手上有的也丟掉(uiux_need_from_aibd)
k r40/r40-need.js "un.includes(c.kind) || !AIBD.includes(c.kind)" "!AIBD.includes(c.kind)"
# UN10 沒有就寫 0(uiux_need_three_numbers)
k r40/r40-need.js "e.textContent = v; e.hidden = !v;" "e.textContent = v || '0'; e.hidden = false;"
# UN11 沒有開著的對話，也寫一個按不進去的數字(uiux_need_number_with_nowhere_to_press)
k r40/r40-need.js "(some() ? first : null)" "(first || D)"
# UN12 按左邊的數字，沒有到那一位(uiux_need_number_opens)
k r40/r40-need.js "w.__needOpen(c); else want" "w.__needOpen(''); else want"
# UN13 對話框還沒好就按，之後沒有打開(uiux_need_number_opens)
k r40/r40-need.js "else want = { c, at: Date.now() };" ""
# UN14 展開的分類也寫加總，跟裡面的重複(uiux_need_numbers_wired)
k r40/shell.js "\${!op&&globalThis.r40need?ndMk(p.all):''}\${esc(p.t)}</span>" "\${globalThis.r40need?ndMk(p.all):''}\${esc(p.t)}</span>"
# UN15 改到共用的翻譯鍵:設定頁的「預覽」也變成工作台(uiux_need_tab_renamed_with_its_own_key)
k r40/r40-i18n.js "    '預覽': ['Preview', 'プレビュー', '미리보기']," "    '預覽': ['Workspace', 'ワークスペース', '워크스페이스'],"
# UN16 分頁還叫預覽(uiux_need_tab_renamed_with_its_own_key)
k r40/shell.js "['talk','工作台']" "['talk','預覽']"
# UN17 開會結論沒有進待決(uiux_need_six_kinds)
k ws.js "for (const t of rv.list) L.push({ kind: 'council'," "for (const t of []) L.push({ kind: 'council',"
# UN18 AI 寫的字沒有跳脫(uiux_need_escaped_and_no_way_to_approve)
k ws.js "data-no-t' : ''}>\${esc(q)}</div>" "data-no-t' : ''}>\${q}</div>"
# UN19 交給外框的帶了內容(uiux_need_same_list_outside)
k ws.js "({ id: x.id, kind: x.kind, seats: x.seats, n: x.n }))" "({ id: x.id, kind: x.kind, seats: x.seats, n: x.n, title: x.h }))"
# UN20 收起來的不說還有幾件(uiux_need_three_each)
k ws.js "return i > 3 && !all[x.kind] ? '' : needOne(x, V);" "return needOne(x, V);"
# UN21 它早就又做過事，還說出錯停著(uiux_need_error_that_is_over)
k ws.js "!(N.ms(r.room_since) > t + 5000)" "true"
# UN22 額度用完也算出錯，要你決定(uiux_need_error_that_is_over)
k ws.js "r.err ? r.err.why !== 'provider_limit' :" "r.err ? true :"
# UN23 時間到了無聲消失(uiux_need_gone_leaves_a_line)
k ws.js "if (late || shut) S.needLog" "if (shut) S.needLog"
# UN24 到期了，數字還留著(uiux_need_countdown_ends)
k ws.js "if (S.needDue && S.needDue <= now) { S.needDue = 0; render(); }" ""
# UN25 分頁藏著還在數(uiux_need_tick_while_hidden)
k ws.js "    if (document.hidden) return; const now = Date.now();" "    const now = Date.now();"
# UN26 舊 aibd 沒有這一條，每次都再問(uiux_need_no_route_asked_again)
k ws.js "[401, 403, 404, 405, 501].includes(e.status)) S.needsOff = true;" "false) S.needsOff = true;"
# UN27 沒等滿 10 分鐘就跳通知(uiux_need_notify_ten_minutes)
k ws.js "        if (x.wait) continue;" "        "
# UN28 有期限的也等 10 分鐘(uiux_need_notify_ten_minutes)
k ws.js "const pnWait = (key, since, end, now) => !end &&" "const pnWait = (key, since, end, now) =>"
# UN29 通知那一筆帶了內容(uiux_need_notify_says_who_only)
k ws.js "wait: pnWait(x.id, x.since, x.deadline, now), ...pnAlso(x) })) : [];" "wait: pnWait(x.id, x.since, x.deadline, now), ...pnAlso(x), text: x.h })) : [];"
# UN30 連線那一條又自己發，不算進一小時上限(uiux_need_net_same_cap)
k ws.js "if (S.netCards > 0 && S.netSeq && " "if (false && "
# UN31 開會那顆鈕送的內容變了(uiux_council_press)
k r40/r40-chat-data.js "    if (RV_BUSY.has(cid)) return; RV_BUSY.add(cid); delete RV_SAID[cid];" "    RV_BUSY.add(cid); delete RV_SAID[cid];"
# UN32 沒送出去，卡上沒寫原因(uiux_council_failed_keeps_card)
k r40/r40-chat-data.js "else RV_SAID[cid] = RV_WHY[c] ||" "else RV_SAID.x = RV_WHY[c] ||"
# UN33 別的分頁決定過了，這裡還在等你(uiux_need_already_handled)
k r40/r40-chat-data.js "if (c === 'already_reviewed') RV_OLD.add(cid); else" "if (c === 'already_reviewed') ; else"
# UN34 不用按指紋的請求也算進來(uiux_need_consent_only_sheets)
k r40/r40-consent.js "ST.list.filter(sheet).map(" "ST.list.map("
# UN35 簽核單讀不到，不說(uiux_need_consent_unread)
k r40/r40-consent.js "      told(!ST.off, '');" ""
# UN36 沒載 r40-need.js(uiux_need_numbers_wired)
k r40/r40-data.js "nd.src = 'r40-need.js';" "nd.src = 'r40-need-x.js';"
# UN37 有一部分讀不到的時候，時間到的那一行沒有留(uiux_need_late_even_when_part_unread)
k ws.js "if (cur.has(id) || (!late && !sure)) continue;" "if (cur.has(id) || !sure) continue;"
# UN38 這一次讀不到，上一次等你的都不見(uiux_need_lost_read_keeps_last)
k ws.js "S.needsBad = N.lost(e, S.needs);" "S.needsBad = false;"
# UN39 只有 aibd 知道的那幾種，讀不到時當成沒有(uiux_need_lost_read_outside)
k r40/r40-need.js ".concat(ONLY, own || [])" ".concat(own || [])"
# UN40 影響兩位的登入，只算第一位(uiux_need_login_every_seat)
k r40/r40-need.js "seats: [s.seat_id].concat(Array.isArray(s.seats) ? s.seats : [])" "seats: [s.seat_id]"
# UN41 清單才有的登入，沒有登入的鈕(uiux_need_login_every_seat)
k ws.js "(!x.far || x.relog)" "!x.far"
# UN42 會照位置對，按到別場(uiux_need_council_by_id)
k r40/r40-need.js "council: (d, c) => !!d.about.council && c.id === 'council:' + d.about.council" "council: () => true"
# UN43 出錯那張對不上，出兩張(uiux_need_broken_joined)
k r40/r40-need.js "const SAME = { broken: meet, " "const SAME = { "
# UN44 晚點再說只送這一頁的編號，下一次又回來(uiux_need_broken_joined)
k ws.js "return x ? x.ids.filter((i) => i !== card" "return x ? [].filter((i) => i !== card"
# UN45 沒收成還是藏起來(uiux_need_dismiss_both)
k ws.js "for (const i of ids) S.dismissed.delete(i); if (!calm)" "if (!calm)"
# UN46 下一步按 X，aibd 那一份沒有收(uiux_need_dismiss_wired)
k ws.js "if (also.length) needOff(also);" ""
# UN47 人格卡照位置對，按到另一張(uiux_need_next_and_persona_ids)
k r40/r40-need.js "!!d.ask && c.id === 'pp:' + d.ask" "meet(d, c)"
# UN48 代號當成話寫出來(uiux_need_why_is_a_code)
k ws.js "NEED_WHY[x.kind + ':' + x.why] : '')" "NEED_WHY[x.kind + ':' + x.why] : x.why)"
# UN49 簽核單超過 20 張，多的算兩次(uiux_need_consent_more_twice)
k r40/r40-need.js "c.id === 'consent:more' ? un.includes('consent') : " ""
# UN50 想放大權限，把真的出錯蓋掉(uiux_need_raise_keeps_broken)
k r40/r40-need.js "['login', 'quota'].includes(x.kind)" "['login', 'quota', 'raise'].includes(x.kind)"
# UN51 想連網址那張，沒有寫連去哪裡(uiux_need_net_has_a_place)
k ws.js "q = x.title || net," "q = x.title,"
# UN52 那一位不在，落到共同對話(uiux_need_open_unknown_seat)
k ws.js "if (D.cur !== was) D.go(was || ''); return no();" "return true;"
# UN53 換一份清單又跳一次通知(uiux_need_notify_once_a_matter)
k ws.js "{ also: x.ids }" "{}"
# UN54 開頁時還沒等滿的，記成看過，永遠不跳(uiux_need_notify_once_a_matter)
k ws.js "for (const x of items) if (!x.wait) for" "for (const x of items) for"
# UN55 連線那一張，說過又說一次(uiux_need_net_notified_once)
k ws.js "{ was: ['net:' + S.netSeq] }" "{}"
# UN56 換了編號，說那一位已經關掉(uiux_need_new_id_is_not_gone)
k ws.js "if (!cur.has(id) && x.ids.some((i) => all.has(i))) { was.delete(id); continue; }" ""
# UN57 小串流沒點名 needs.changed，清單變了不會來(uiux_need_stream_first_then_read)
k r40/r40-consent.js "types=consent.pending,consent.done,needs.changed" "types=consent.pending,consent.done"
# UN58 還沒接上就先讀清單，中間變的會漏(uiux_need_stream_first_then_read)
k r40/r40-consent.js "      const r = await ST.sse(STREAM, ctl.signal);" "      need(''); const r = await ST.sse(STREAM, ctl.signal);"
# UN59 接上了不再讀一次，第二個分頁和斷線重連會漏(uiux_need_stream_first_then_read)
k r40/r40-consent.js "      need(''); // 先接上、再讀清單" "      // 先接上、再讀清單"
# UN60 對話框的主串流被點名，其他事件都收不到(uiux_need_main_stream_names_nothing)
k ws.js "/api/v1/events/stream?keys=1'" "/api/v1/events/stream?keys=1&types=needs.changed'"
# UN61 rev 一樣也重讀(uiux_need_changed_reads_once)
k ws.js " && S.needs.rev === rev)) return;" " && false)) return;"
# UN62 讀的時候又變了，不再讀(uiux_need_changed_reads_once)
k ws.js "    if (S.needsAgain) await needsRead(); // 讀的時候又變了" ""
# UN63 先問的那一次晚回來，蓋掉新的(uiux_need_changed_outside)
k r40/r40-need.js "    if (me !== nth) return; // 後來又讀了一次" "    // 後來又讀了一次"
# UN64 aibd 換過版說清單變了，還當作沒有這一條(uiux_need_changed_after_an_upgrade)
k ws.js "if (rev) S.needsOff = false; " ""
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-need-pages: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-need-pages: 全咬"
