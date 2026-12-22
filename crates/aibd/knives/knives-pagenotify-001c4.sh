#!/usr/bin/env bash
# aib-knives: os=unix
# 001c4 頁面系統通知 + 收件匣不給示意列(9ad07 12-07 急;OPINION-msg-001c4 第 4 題)
# k broken turn the_page_is_checked_without_a_browser (ws-static) red. 每把後面 [ ] 是 ws-static 該紅的 reason(本機用 node 逐把核)。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# PN1 開頁時已在的也跳(沒有基準) [pn_first_read_notifies]
k 'if (st.cnt[k] === undefined) { st.cnt[k] = c; for (const x of items) if (!x.wait) for (const i of names(x)) st.seen.add(k + '\'':'\'' + i); continue; }' 'if (st.cnt[k] === undefined) { st.cnt[k] = 0; for (const x of items) st.seen.add(k + '\'':'\'' + x.key + '\''!'\''); }'
# PN2 還沒讀到也拿來當基準 [pn_not_ready_used_as_base]
k 'const v = src[k]; if (!v || !v.ready) continue;' 'const v = src[k]; if (!v) continue;'
# PN3 分頁在前面也跳 [pn_visible_notifies]
k 'if (hidden && granted && st.sent.length < PN_MAX)' 'if (granted && st.sent.length < PN_MAX)'
# PN4 沒權限也算一則(或照跳) [pn_without_permission]
k 'if (hidden && granted && st.sent.length < PN_MAX)' 'if (hidden && st.sent.length < PN_MAX)'
# PN5 每小時上限放寬 [pn_hour_cap]
k 'if (hidden && granted && st.sent.length < PN_MAX)' 'if (hidden && granted && st.sent.length < PN_MAX + 2)'
# PN6 一小時窗不滾(滿了就永遠不跳) [pn_cap_never_resets]
k 'st.sent = st.sent.filter((t) => now - t < PN_WIN);' 'st.sent = st.sent.filter((t) => now - t < PN_WIN || true);'
# PN8 前面看過的切到背景又補跳 [pn_seen_in_front_replayed]
k $'        const key = k + \':\' + x.key;\n        st.seen.add(key);' $'        const key = k + \':\' + x.key;\n        if (hidden) st.seen.add(key);'
# PN9 同一件重讀又跳 [pn_same_item_twice]
k '      const fresh = items.filter((x) => !st.seen.has(k + '\'':'\'' + x.key));' '      const fresh = items.filter((x) => !st.seen.has(k + '\'':'\'' + x.key) || c === 1);'
# PN10 件數多了看不到是哪件就不跳 [pn_count_only_missed]
k 'if (!fresh.length && c > st.cnt[k] && items.length < c) fresh.push(' 'if (false && c > st.cnt[k] && items.length < c) fresh.push('
# PN11 列得全也用不帶席名的那則 [pn_same_item_twice]
k 'if (!fresh.length && c > st.cnt[k] && items.length < c) fresh.push(' 'if (!fresh.length && c > st.cnt[k] && items.length <= c) fresh.push('
# PN12 件數沒變也用不帶席名的那則 [pn_count_only_repeats]
k 'if (!fresh.length && c > st.cnt[k] && items.length < c) fresh.push(' 'if (!fresh.length && c >= st.cnt[k] && items.length < c) fresh.push('
# PN36 件數沒變就不看新件(aeb5c M1) [pn_swap_silent]
k '      const fresh = items.filter((x) => !st.seen.has(k + '\'':'\'' + x.key));' '      const fresh = c <= st.cnt[k] ? [] : items.filter((x) => !st.seen.has(k + '\'':'\'' + x.key));'
# PN13 席名不去控制 / 換行字元 [pn_text_shape]
k 'const PN_BAD = /[\u0000-\u001f\u007f-\u009f\u200b' 'const PN_BAD = /[\u0000\u200b'
# PN14 席名不截 [pn_name_not_clipped]
k '.replace(PN_BAD, '\'''\'').trim().slice(0, 24) : '\'''\''; };' '.replace(PN_BAD, '\'''\'').trim().slice(0, 64) : '\'''\''; };'
# PN15 不知道哪一席也寫席名(空的) [pn_text_without_seat]
k '(u ? '\''有一件急件,打開 AIB 看'\'' : '\''有一件要你決定,打開 AIB 看'\''); };' '(u ? '\'' 有急件,打開 AIB 看'\'' : '\'' 要你決定,打開 AIB 看'\''); };'
# PN34 席名不去改方向 / 看不見的字 [pn_name_keeps_bidi]
k '\u200b-\u200f\u2028-\u202e\u2066-\u2069\ufeff]/g;' '\u2028\u2029]/g;'
# PN35 找不到這一席就拿 seat 字串當席名 [pn_unknown_seat_named]
k 'return s ? String(seatName(s)).replace(PN_BAD' 'return id ? String(s ? seatName(s) : id).replace(PN_BAD'
# PN16 通知帶席寫的字 [pn_text_reads_seat_words]
k 'new Notification('\''AIB'\'', { body: pnText(x), tag:' 'new Notification('\''AIB'\'', { body: pnText(x) + (x.text || '\'''\''), tag:'
# PN17 等你決定不等卡槽讀到 [pn_src_ready_before_load]
k 'd: { ready: !!S.slotsDone, count:' 'd: { ready: true || !!S.slotsDone, count:'
# PN18 急件不等 inbox 讀到 [pn_src_ready_before_load]
k 'u: { ready: !!ib, count:' 'u: { ready: true || !!ib, count:'
# PN19 以前的題目也算 [pn_src_decide_items]
k $'.filter((x) => !isPast(x));\n    const ib = S.inbox' $'.filter((x) => true || !isPast(x));\n    const ib = S.inbox'
# PN20 第 1 格第 1 頁以外的卡不算 [pn_src_decide_items]
k '(G[1] || []).concat((EVP[1] && EVP[1].cards) || [])' '(G[1] || []).concat([] || EVP[1])'
# PN21 結了 / 被取代的急件也算 [pn_src_urgent_items]
k 'm.level === '\''urgent'\'' && !m.done_at && !m.superseded_by && m.id' 'm.level === '\''urgent'\'' && m.id'
# PN22 一般信也算急件 [pn_src_urgent_items]
k 'm.level === '\''urgent'\'' && !m.done_at && !m.superseded_by && m.id' '!m.done_at && !m.superseded_by && m.id'
# PN23 render 沒叫 pnTick [pn_not_wired]
k '    try { pnTick(); } catch (e) { /* 系統通知壞了不擋畫面 */ }' '    try { 0 && pnTick(); } catch (e) { /* 系統通知壞了不擋畫面 */ }'
# PN24 已拒絕也出「開啟通知」鈕 [pn_not_wired]
k 'pnPerm() === '\''default'\'' ?' 'pnPerm() !== '\''granted'\'' ?'
# PN25 不等按鈕自己問權限 [pn_asks_without_click]
k 'const hidden = typeof document !== '\''undefined'\'' && !!document.hidden;' 'const hidden = typeof document !== '\''undefined'\'' && !!document.hidden; if (pnPerm() === '\''default'\'') pnAsk();'
# PN26 沒有 inbox 又出示意列 [cinb_not_same_source]
k 'const demo = false, R = S.inbox ? S.inbox.rows || [] : [];' 'const demo = false, R = S.inbox ? S.inbox.rows || [] : [{ id: '\''demo-1'\'', from_seat: '\''seat:'\'' + s.seat_id, first_line: '\''示意'\'' }];'
# PN27 有 inbox 卻不列 [cinb_not_same_source]
k 'const demo = false, R = S.inbox ? S.inbox.rows || [] : [];' 'const demo = false, R = S.inbox ? [] || S.inbox.rows : [];'
# PN28 背景重拉不看通知權限 [pn_bg_without_permission]
k $'    if (pnPerm() !== \'granted\') return false;\n    const w = PN_BG' $'    if (pnPerm() === \'denied\') return false;\n    const w = PN_BG'
# PN29 背景重拉不限 15 秒 [pn_bg_not_throttled]
k '    if (w <= 0) { pnBg.at = now; return true; }' '    if (w <= PN_BG) { pnBg.at = now; return true; }'
# PN30 擋下的那次不補拉 [pn_bg_not_throttled]
k '    if (!pnBg.t) pnBg.t = setTimeout(() => { pnBg.t = 0; tick(); }, w);' '    if (!pnBg.t && false) pnBg.t = setTimeout(() => { pnBg.t = 0; tick(); }, w);'
# PN31 補拉一直疊 [pn_bg_retry_piles_up]
k '    if (!pnBg.t) pnBg.t = setTimeout(() => { pnBg.t = 0; tick(); }, w);' '    if (!pnBg.t || true) pnBg.t = setTimeout(() => { pnBg.t = 0; tick(); }, w);'
# PN32 tick 不放背景輕拉 [pn_bg_not_wired]
k '    if (!force && document.hidden) { if (!pnBgOk()) return; busy = true;' '    if (!force && document.hidden && false) { if (!pnBgOk()) return; busy = true;'
# PN37 背景每次都拉 inbox(30 秒超過 3 個) [pn_bg_pull_over_three]
k 'const withInbox = (pnBg.n++ % 2) === 0;' 'const withInbox = (pnBg.n++ % 2) === 0 || pnBg.n > 0;'
# PN38 背景從不拉 inbox [pn_bg_pull_no_inbox]
k 'const withInbox = (pnBg.n++ % 2) === 0;' 'const withInbox = (pnBg.n++ % 2) === 0 && pnBg.n < 0;'
# PN39 背景只拉第一次 inbox [pn_bg_pull_inbox_never_again]
k 'const withInbox = (pnBg.n++ % 2) === 0;' 'const withInbox = (pnBg.n++ % 2) === 0 && pnBg.n < 2;'
# PN40 沒配對也背景拉 [pn_bg_pull_unpaired]
k $'    if (!S.paired || !token()) return;\n    const withInbox' $'    if (!token()) return;\n    const withInbox'
# PN41 背景拉回來不寫卡槽 [pn_bg_pull_no_inbox]
k '    if (sl) { slotsTake(sl); S.slotsDone = true; }' '    if (sl) { S.slotsDone = true; }'
# PN42 loadCore 不走 slotsTake [pn_bg_take_split]
k '        if (slotsR || (res[4] && res[4].status === '\''fulfilled'\'')) slotsTake(slotsR);' '        if (slotsR || (res[4] && res[4].status === '\''fulfilled'\'')) slotsTake(slotsR || null);'
# PN43 快取鍵回到看件數 [pn_evkey_swap]
k ''\'':'\'' + slotIdsKey(k);' ''\'':'\'' + (slotCount(k) || slotIdsKey(k));'
# PN44 卡號不排序 [pn_evkey_order]
k '.map((c) => String(c.card_id)).sort().join('\''|'\'');' '.map((c) => String(c.card_id)).join('\''|'\'');'
# PN45 別類的卡也算進鍵 [pn_evkey_other_slot]
k '=== k).map((c) => String(c.card_id)).sort()' '>= 0 || k).map((c) => String(c.card_id)).sort()'
# PN46 背景輕拉中回到前景的 tick(true) 被吃掉 [pn_bg_not_wired]
k 'if (!S.add) render(); if (again) { again = false; setTimeout(() => tick(true), 0); } } return; }' 'if (!S.add) render(); if (again && false) { again = false; setTimeout(() => tick(true), 0); } } return; }'
# PN33 沒事時「開啟通知」鈕看不到 [pn_button_hidden_when_nothing_waits]
k '&& !rd && !(typeof pnBtn === '\''function'\'' && pnBtn())) return '\'''\'';' '&& !rd && !(typeof pnBtn === '\''function'\'' && false)) return '\'''\'';'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-pagenotify-001c4: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-pagenotify-001c4: 全咬"
