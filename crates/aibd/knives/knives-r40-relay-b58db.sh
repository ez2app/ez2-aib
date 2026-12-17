#!/usr/bin/env bash
# aib-knives: os=any
# r45 撞上限自動換帳號的倒數卡(b58db 12-17;9ad07 q_c7e4a4cd 派):刀照目標檔分，錨 r40-relay.js、ws.js 那幾處、chat.html、r40-data.js、r40-i18n 那幾句
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# RL1 倒數不照 ends_at 算(開頁晚了還從 30 倒;r45_relay_ends_at)
k r40/r40-relay.js "const left = (c, nowS) => Math.max(0, Math.ceil(c.ends - nowS));" "const left = (c, nowS) => 30;"
# RL2 到時間停在 0、不寫換帳號中(r45_relay_ends_at)
k r40/r40-relay.js "if (c.chose === 'now' || nowS >= c.ends) return 'going';" "if (c.chose === 'now') return 'going';"
# RL3 一直沒換好也不出聲(r45_relay_ends_at)
k r40/r40-relay.js "if (nowS > c.ends + STUCK_S) return 'stuck';" ""
# RL4 對話那一行寫倒數卡上的 to,不是實際換到的(r45_relay_done_uses_relay_to)
k r40/r40-relay.js "push('ok', { from: lbl(p.from_label), to: lbl(p.to_label)," "push('ok', { from: lbl(p.from_label), to: c ? c.to : lbl(p.to_label),"
# RL5 換好了卡不收(r45_relay_done_uses_relay_to)
k r40/r40-relay.js "if (mine) delete st.cd[seat]; st.held.delete(seat); delete st.fail[seat];" "st.held.delete(seat); delete st.fail[seat];"
# RL6 同一筆事件收兩次(串流和歷史各一次;r45_relay_done_uses_relay_to)
k r40/r40-relay.js "const k = keyOf(e); if (st.seen.has(k)) return false; st.seen.add(k);" ""
# RL7 舊的倒數蓋掉新的(r45_relay_done_uses_relay_to)
k r40/r40-relay.js "const old = st.cd[seat]; if (old && old.at > at) return false;" ""
# RL8 十位疊十張卡、沒有合併(r45_relay_many_one_card)
k r40/r40-relay.js "    if (v.n === 1) {" "    if (v.n >= 1) {"
# RL9 沒有「全部這次不換」(r45_relay_many_one_card)
k r40/r40-relay.js "const all = can && v.ncd ?" "const all = false ?"
# RL10 aibd 不收 relay_choose 也畫鈕(按了沒反應;r45_relay_one_card)
k r40/r40-relay.js "(can && x.state === 'cd' ?" "(x.state === 'cd' ?"
# RL11 這次不換了卡還在(r45_relay_skip)
k r40/r40-relay.js "if (how === 'skip' && c) { delete st.cd[seat]; st.held.add(seat);" "if (how === 'skip' && c) { st.held.add(seat);"
# RL12 認不得的原因不寫(r45_relay_skip)
k r40/r40-relay.js "const whyText = (w) => (w && WHY[w]) || plain(w || '')" "const whyText = (w) => (w && WHY[w]) || '' && plain(w || '')"
# RL13 卡上的帳號名不跳脫(r45_relay_escaped)
k r40/r40-relay.js '<b class="rlt">${esc(head1(x))}</b>' '<b class="rlt">${head1(x)}</b>'
# RL14 帳號名不截、控制字元照放(r45_relay_escaped)
k r40/r40-relay.js "replace(/[\u0000-\u001f\u007f]/g, ' ').slice(0, 40);" "replace(/x^/g, ' ');"
# RL15 串流來的倒數不當下畫(r45_relay_hooked)
k ws.js $'if (R40_FRAME && blk.includes(\'"account.relay\') && window.__r40Relay) {' 'if (false) {'
# RL16 重開頁面不讀倒數的歷史(r45_relay_hooked)
k ws.js "'seat.merge_unsafe', 'account.relay_countdown', 'account.relay', 'account.relay_chosen', 'account.relay_countdown_end', 'account.relay_failed']).join(',');" "'seat.merge_unsafe']).join(',');"
# RL17 對話裡沒有那一行(r45_relay_hooked)
k ws.js "typeof window !== 'undefined' && window.__r40Relay ? window.__r40Relay.rows(s.seat_id) : []" "[]"
# RL18 對話頁沒載(r45_relay_hooked)
k r40/chat.html '<script src="r40-relay.js"></script>' ''
# RL19 外框沒載(r45_relay_hooked)
k r40/r40-data.js "rl.src = 'r40-relay.js';" "rl.src = '';"
# RL20 重畫時搶焦點(r45_relay_hooked)
k r40/r40-relay.js "a && box.contains(a) ?" "a ?"
# RL21 卡上那句沒翻(r45_relay_lang)
k r40/r40-i18n.js "['{x} 額滿，{n} 秒後換到 {y} 接著做'," "['{x} 額滿，{n} 秒後換到 {y} 接著做(x)',"
# RL22 對話那一行沒翻(r45_relay_lang)
k r40/r40-i18n.js "['{n} 已停，這位 AI 會等你({x} 額滿，這次不換)'," "['{n} 已停，這位 AI 會等你({x} 額滿，這次不換)(x)',"
# RL23 別的分頁按了這次不換，這頁照倒數(r45_relay_18992_five)
k r40/r40-relay.js "if (p.chose === 'skip') { if (mine)" "if (false) { if (mine)"
# RL24 停著的席「改成現在換」沒反應(r45_relay_18992_five)
k r40/r40-relay.js "if (how === 'now' && st.held.has(seat)) {" "if (false) {"
# RL25 moving 不寫換帳號中(r45_relay_18992_five)
k r40/r40-relay.js "if (p.outcome === 'moving') { c.chose = 'now'; return true; }" "if (p.outcome === 'moving') { return true; }"
# RL26 換不成沒有卡(r45_relay_18992_five)
k r40/r40-relay.js "st.fail[seat] = { seat," "st.failX = { seat,"
# RL27 換不成的卡一直不收(r45_relay_18992_five)
k r40/r40-relay.js "concat(Object.values(st.fail || {}).filter((f) => nowS - f.at < FAIL_SHOW_S))" "concat(Object.values(st.fail || {}))"
# RL28 重開頁面不知道哪幾席停著(r45_relay_18992_five)
k r40/r40-relay.js "!st.held.has(s) && !st.cd[s]) { st.held.add(s); ch = true; }" "!st.held.has(s) && !st.cd[s]) { ch = true; }"
# RL29 acct_list 蓋掉事件給的倒數(r45_relay_18992_five)
k r40/r40-relay.js "if (!/^seat_/.test(seat) || !ends || st.cd[seat]) continue;" "if (!/^seat_/.test(seat) || !ends) continue;"
# RL30 換不成的原因不翻白話(r45_relay_18992_five)
k r40/r40-relay.js "all_full: '所有帳號都滿了', " ""
# RL31 事件歷史裡的 chosen / end / failed 不交給卡(r45_relay_hooked)
k ws.js "e.type === 'account.relay_chosen' || e.type === 'account.relay_countdown_end' || e.type === 'account.relay_failed') && typeof window" "false) && typeof window"
# RL32 帳號名的雙向控制字(RLO)照放,「A → B」可能顯示成反方向(afb95 L1;r45_relay_bidi)
k r40/r40-relay.js "const lbl = (x) => plain(x).replace(" "const lbl = (x) => String(x == null ? '' : x).replace("
# RL33 認不得的原因照原文時零寬字照放(afb95 L1;r45_relay_bidi)
k r40/r40-relay.js "|| plain(w || '').replace(/[" "|| String(w || '').replace(/["
# RL34 按了這次不換，對話頁再送舊清單那一位又閃回來(afb95 L2;r45_relay_bidi)
k r40/r40-relay.js "if (how === 'skip') { if (c) gone.add(c.seat + ':' + c.ends); LIST" "if (how === 'skip') { LIST"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-relay-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-relay-b58db: 全咬"
