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
k r40/r40-relay.js "const old = st.cd[seat]; if ((old && old.at > at) ||" "const old = null; if ("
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
k ws.js $'if (R40_FRAME && (blk.includes(\'"account.relay\') || blk.includes(\'"account.resumed\')) && window.__r40Relay) {' 'if (false) {'
# RL16 重開頁面不讀倒數的歷史(先紅在 perf_worktree_types_cover_loop;後面還有 r45_relay_hooked)
k ws.js "'seat.merge_unsafe', 'account.relay_countdown', 'account.relay', 'account.relay_chosen', 'account.relay_countdown_end', 'account.relay_failed', 'account.relay_not_started', 'account.resumed']).join(',');" "'seat.merge_unsafe']).join(',');"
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
k r40/r40-relay.js "st.fail[seat] = { seat, from: c" "st.failX = { seat, from: c"
# RL27 換不成的卡一直不收(r45_relay_18992_five)
k r40/r40-relay.js "concat(Object.values(st.fail || {}).filter((f) => nowS - f.at < FAIL_SHOW_S))" "concat(Object.values(st.fail || {}))"
# RL28 重開頁面不知道哪幾席停著(r45_relay_18992_five)
k r40/r40-relay.js "!st.held.has(s) && !st.cd[s]) { st.held.add(s); ch = true; }" "!st.held.has(s) && !st.cd[s]) { ch = true; }"
# RL29 acct_list 蓋掉事件給的倒數(r45_relay_18992_five)
k r40/r40-relay.js "if (!/^seat_/.test(seat) || !ends || st.cd[seat]) continue;" "if (!/^seat_/.test(seat) || !ends) continue;"
# RL30 換不成的原因不翻白話(r45_relay_18992_five)
k r40/r40-relay.js "all_full: '所有帳號都滿了', " ""
# RL31 事件歷史裡的 chosen / end / failed 不交給卡(r45_relay_hooked)
k ws.js "e.type === 'account.relay_chosen' || e.type === 'account.relay_countdown_end' || e.type === 'account.relay_failed' || e.type === 'account.relay_not_started' || e.type === 'account.resumed') && typeof window" "false) && typeof window"
# RL32 帳號名的雙向控制字(RLO)照放,「A → B」可能顯示成反方向(afb95 L1;r45_relay_bidi)
k r40/r40-relay.js "const lbl = (x) => plain(x).replace(" "const lbl = (x) => String(x == null ? '' : x).replace("
# RL33 認不得的原因照原文時零寬字照放(afb95 L1;r45_relay_bidi)
k r40/r40-relay.js "|| plain(w || '').replace(/[" "|| String(w || '').replace(/["
# RL34 按了這次不換，對話頁再送舊清單那一位又閃回來(afb95 L2;r45_relay_bidi)
k r40/r40-relay.js "if (how === 'skip') { if (c) gone.add(c.seat + ':' + c.ends); LIST" "if (how === 'skip') { LIST"
# RL35 帳號已經換了，卡上還寫「沒換成帳號」(r46_relay_not_started_says_moved)
k r40/r40-relay.js "    if (c.ns) return 'nostart';" ""
# RL36 沒開起來的不寫要你做什麼(先紅在 r46_relay_not_started_says_moved;後面還有 r46_relay_not_started_next_step)
k r40/r40-relay.js "start_failed: 'AI 程式沒能啟動。請在左欄「已關閉的 AI」按「再啟動」'," "start_failed: 'AI 程式沒能啟動',"
# RL37 表外的 why 不照 other，會畫出 undefined 或函式原文(r46_relay_not_started_next_step)
k r40/r40-relay.js "(Object.prototype.hasOwnProperty.call(NS_WHY, w) ? NS_WHY[w] : NS_WHY.other)" "NS_WHY[w]"
# RL38 已經在跑的也跳紅卡(r46_relay_runs_already_quiet)
k r40/r40-relay.js "if (why === 'runs_already' || p.path" "if (p.path"
# RL39 開起來之前的那一段也算，卡一出來就收掉(先紅在 r46_relay_not_started_reopen;後面還有 r46_relay_not_started_settles)
k r40/r40-relay.js "x.state === 'running' && tsOf(x.started_at) > f.at)" "x.state === 'running')"
# RL40 真的開起來了，卡還留著說沒開(先紅在 r46_relay_not_started_reopen;後面還有 r46_relay_not_started_settles)
k r40/r40-relay.js "{ delete st.fail[f.seat]; ch = true; }" "{ ch = false; }"
# RL41 連「沒換成帳號」的卡也被收掉(r46_relay_not_started_settles)
k r40/r40-relay.js "if (f.ns && (Array.isArray(sessions)" "if ((Array.isArray(sessions)"
# RL42 多位時寫成「換帳號中」(r46_relay_not_started_many)
k r40/r40-relay.js ": ns === v.n ? " ": ns < 0 ? "
# RL43 日文少一句，卡上露出中文(r46_relay_not_started_lang)
k r40/r40-i18n.js "'AI プログラムを起動できませんでした。左の「終了した AI」で「再起動」を押してください', 'AI 프로그램" "'AI 程式沒能啟動。請在左欄「已關閉的 AI」按「再啟動」', 'AI 프로그램"
# RL44 重開頁面時不讀這個事件(先紅在 perf_worktree_types_cover_loop;後面還有 r45_relay_hooked)
k ws.js "'account.relay_failed', 'account.relay_not_started', 'account.resumed']" "'account.relay_failed', 'account.resumed']"
# RL45 席開起來了沒有人告訴卡(r45_relay_hooked)
k ws.js "window.__r40Relay.sess) window.__r40Relay.sess(S.sessions);" "window.__r40Relay.sess) void 0;"
# RL46 停用帳號時同一席說兩次(r46_relay_disabled_said_once)
k r40/r40-relay.js " || p.path === 'disabled') delete" ") delete"
# RL47 停用窗把「換好了沒開起來」寫成等換帳號(r46_relay_disabled_said_once)
k r40/r40-acct.js "x.rejoin_failed === 'restart_refused' ? w('rjNoStart') : " ""
# RL48 席早就開好了，重開頁面還是留著卡(r46_relay_not_started_reopen)
k r40/r40-relay.js "if (e.type === 'account.relay_not_started') settle(ST, SS); post();" "post();"
# RL49 換的時候它還有工作，卡停在「換帳號中」(r46_relay_waits_card)
k r40/r40-relay.js "      if (mine) delete st.cd[seat]; delete st.fail[seat]; // 「換帳號中…」收掉" "      // 「換帳號中…」收掉"
# RL50 在等工作做完，卡上寫成「換帳號中」(r46_relay_waits_card)
k r40/r40-relay.js "if (c.wait) return 'wait';" ""
# RL51 沒有上限的也寫最晚幾點(r46_relay_waits_no_cap)
k r40/r40-relay.js "x.why === 'background_work' && x.cap ?" "true ?"
# RL52 等待結束了，卡還在(r46_relay_wait_ends)
k r40/r40-relay.js "delete st.wait[seat]; if (p.outcome" "if (p.outcome"
# RL53 等到上限的倒數不說會停掉程式(r46_relay_cap_says_stops)
k r40/r40-relay.js "x.state === 'cd' && x.kill ? killWord(x) : " ""
# RL54 重開頁面讀到的倒數漏了會停掉程式(r46_relay_cap_says_stops)
k r40/r40-relay.js "at: ends - 30, chose: '', kill: p.cap === true," "at: ends - 30, chose: '', kill: false,"
# RL55 沒讀到寫成已經停了(r46_relay_forced_row)
k r40/r40-relay.js "if (x.gone === null || x.still === null)" "if (false)"
# RL56 日文少一句，露出中文(r46_relay_wait_lang)
k r40/r40-i18n.js "'まだ切り替えません。作業が終わるのを待っています'" "'先不換帳號，等它做完手上的工作'"
# RL57 重開頁面不讀這三種事件(先紅在 perf_worktree_types_cover_loop;後面還有 r45_relay_hooked)
k ws.js "'account.relay_waits', 'account.relay_wait_end', 'account.relay_forced', 'seat.merge_unsafe'" "'seat.merge_unsafe'"
# RL58 沒有帳號名的「已停」留一個空格(r46_relay_skip_no_name)
k r40/r40-relay.js "if (x.kind === 'skip') return x.from ?" "if (x.kind === 'skip') return true ?"
# RL59 等到上限又被擋下，跳「還沒換好」紅卡一直不走(r46_relay_cap_held_again)
k r40/r40-relay.js "!(c.waited && nowS > c.ends + STUCK_S)" "true"
# RL60 看不到還有沒有程式在跑，不說(r46_relay_forced_unseen)
k r40/r40-relay.js "unseen: p.stop === 'observed_clean'" "unseen: false"
# RL61 已經停了又沒開起來，兩分鐘後卡片整張不見(r46_relay_forced_then_silent)
k r40/r40-relay.js "if (st.cd[seat]) st.cd[seat].waited = false;" ""
# RL62 很久以前等過的，一般倒數沒換好也不出紅卡(r46_relay_plain_count_still_red)
k r40/r40-relay.js "waited: p.cap === true }" "waited: !!st.wait[seat] }"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-relay-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-relay-b58db: 全咬"
