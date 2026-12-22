#!/usr/bin/env bash
# aib-knives: os=any
# r44 左欄收合 / 先不提醒 / 封存停著的席(b58db 12-17,Andy 18:1x;9ad07 派):刀照目標檔分，錨 r40-stop.js、shell.js 的 S36b、r40-i18n 那幾句
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# LC1 有新的一席停下來也不再展開(r44_leftcol_rules)
k r40/r40-stop.js "c.every((x) => F.quiet.includes(x)) ? 'slim' : 'full'" "F.quiet.length ? 'slim' : 'full'"
# LC2 收合了還整張畫(反方向;r44_leftcol_rules)
k r40/r40-stop.js "if (F.stopped === 'fold') return 'slim';" ""
# LC3 ✕ 沒記下那時停著的五碼(r44_leftcol_page)
k r40/r40-stop.js "fSave({ ...F, quiet: L.map((x) => x.code) });" "fSave({ ...F, quiet: [] });"
# LC4 收合存到瀏覽器 / 沒存 aibd(r44_leftcol_page)
k r40/r40-stop.js "name: 'leftcol', expected_revision: rev," "name: 'chatbar', expected_revision: rev,"
# LC5 舊 aibd(leftcol 404)沒說還不能記住(r44_leftcol_old_aibd)
k r40/r40-stop.js "if (e && (e.status === 404 || e.status === 400)) FOLD_OLD = true;" ""
# LC6 封存按一下就送(r44_stopped_archive_two_clicks)
k r40/r40-stop.js "if (ask !== id) { ask = id; paint(); return; }" ""
# LC7 封存不走 r40owner(本人驗證;r44_stopped_archive_two_clicks)
k r40/r40-stop.js "try { await window.r40owner.act('seat_archive', { seat_id: id," "try { await Promise.resolve('seat_archive', { seat_id: id,"
# LC8 共同對話那列沒有收合(shell.js 產生檔，先紅在 r40_regen_equals_dist;r44_leftcol_shared_hooked)
k r40/shell.js "window.r40stop&&window.r40stop.shFold&&window.r40stop.shFold()?" "false?"
# LC9 封存幾句不在翻譯表(r44_leftcol_lang)
k r40/r40-i18n.js "    '確定封存?': [" "    '確定封存？': ["
# LC10 quiet 有重複照送(aibd 會 400;r44_leftcol_rules)
k r40/r40-stop.js "[...new Set(o.quiet.filter(" "[...(o.quiet.filter("
# LC11 封存完又寫成「剛開起來」(aeb5c r44 L1 f-22;r45_archive_not_opened)
k r40/r40-stop.js "note[id] = { kind: 'arch', say: '已封存' }; }" "note[id] = { kind: 'up', say: '已封存' }; }"
# LC12 「已封存」那一行沒有四語(r45_archive_not_opened)
k r40/r40-i18n.js "    ['已封存:{x}(在 AI 頁找得回來)', [" "    ['已封存 :{x}(在 AI 頁找得回來)', ["
# LC13 按了「關閉」左欄沒有馬上寫「停止中…」(aeb5c N4;r45_stop_left_seat)
k r40/r40-seat.js "    mark('ing');" "    void 0;"
# LC14 AIB 回那一段結束了也不寫「已停止」(r45_stop_left_seat)
k r40/r40-seat.js "{ mark(rec); try" "{ mark('ing'); try"
# LC15 沒關成還留著「停止中…」(r45_stop_left_seat)
k r40/r40-seat.js "      mark('');" "      void 0;"
# LC16 讀到 sessions 最新那一段結束了,左欄不寫「已停止」(r45_stop_left_data)
k r40/r40-data.js "{ o.stop = k || undefined; ch = true; }" "{ o.stop = k ? o.stop : undefined; ch = true; }"
# LC17 再啟動以後左欄還寫「已停止」(r45_stop_left_data)
k r40/r40-data.js "if (was.stop) { was.stop = undefined; draw(); }" "if (was.stop) { draw(); }"
# LC18 「停止中…」沒有四語(r45_stop_left_lang)
k r40/r40-i18n.js "'停止中…': ['Stopping…'," "'停止中…': ['Stopping',"
# LC19 對話框收到一席結束的事件不叫外框(別處停的席左欄還是要重整;r45_stop_left_events)
#   39ac5 r45 M3:接上串流那一行也送 r40sess,錨點改成事件那一行的 .test(blk)) 開頭(刀的意思不變)
k ws.js ".test(blk)) { try { parent.postMessage({ r40sess: 1 }, location.origin); }" ".test(blk)) { try { void 0; }"
# LC20 外框聽到了也不讀(r45_stop_left_coalesce)
k r40/r40-data.js "e.source === CW.f.contentWindow) sessRead();" "e.source === CW.f.contentWindow) void 0;"
# LC21 讀著的時候又來一筆就漏掉(r45_stop_left_coalesce)
k r40/r40-data.js "if (again) sessRead(); });" "if (again) void 0; });"
# LC22 結束了不看 holds_slot(還佔著位子也寫已停止;9ad07 12-17 N4;r45_stop_left_data)
k r40/r40-data.js "typeof x.holds_slot === 'boolean' ? (x.holds_slot ? 'dirty' : 'ed') :" "false ? 'ed' :"
# LC23 舊後端沒帶 holds_slot 時 stop_unconfirmed 也寫已停止(r45_stop_left_data)
k r40/r40-data.js "x.state === 'stop_unconfirmed' ? 'dirty' : 'ed');" "'ed');"
# LC24 「還沒停乾淨」沒有四語(r45_stop_left_lang)
k r40/r40-i18n.js "'還沒停乾淨': ['Not fully stopped'," "'還沒停乾淨': ['Not stopped',"
# LC25 淺色的還沒停乾淨字對底不夠(r45_stop_left_warn_themes)
k r40/r40-extra.css ':root[data-theme=light] [data-st][data-r="warn"]{--k:#9a5b00;--c:#9a5b00;color:#9a5b00}' ':root[data-theme=light] [data-st][data-r="warn"]{--k:#f0a04a;--c:#f0a04a;color:#f0a04a}'
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-leftcol-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-leftcol-b58db: 全咬"
