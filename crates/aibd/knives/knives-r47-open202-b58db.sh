#!/usr/bin/env bash
# aib-knives: os=any
# r47 開完全權限不能假裝開好(b58db 12-19;DESIGN-r47-open-202 r2 §4):錨 r40-data.js 開席那一段、shell.js 兩句(r40-split S62、S63)
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫先紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# OP1 完全權限改回走 act(),202 直接當結果(r47_open_waits_for_owner)
k r40/r40-data.js 'newAsk ? openAsk(k, a, body()) : openAct(' 'false ? openAsk(k, a, body()) : openAct('
# OP2 沒有席位也寫開好了(r47_open_no_seat_not_open)
k r40/r40-data.js 'if (!(r && (r.seat_id || (r.seat && r.seat.seat_id)))) throw' 'if (false) throw'
# OP3 沒同意還留著那一列(r47_open_refused_row_gone)
k r40/r40-data.js 'if (FIN.includes(e && e.code) && !o.lost) { // 本人沒同意' 'if (false) { // 本人沒同意'
# OP4 沒同意不清暫存的分類和名字(r47_open_refused_row_gone)
k r40/r40-data.js $'if (a.seat === \'new\') { delete SD.in[\'a:\' + tmp]; delete SD.nm[\'a:\' + tmp]; sdKeep(); }' ''
# OP5 兩位同時問(r47_open_one_window_at_a_time)
k r40/r40-data.js 'const p = rsq.catch(() => {}).then(() => { gate(); return fn(); });' 'const p = Promise.resolve().then(() => { gate(); return fn(); });'
# OP6 停著的舊席沒有先排(r47_open_old_no_stops_rest)
k r40/r40-data.js 'isStop(y[0]) - isStop(x[0]) || x[1] - y[1]' 'x[1] - y[1]'
# OP7 第一位沒同意還接著問(r47_open_stops_after_no)
k r40/r40-data.js 'rsq = p.catch(haltBy); return p;' 'rsq = p.catch(() => {}); return p;'
# OP8 舊席沒同意，後面照問(r47_open_old_no_stops_rest)
k r40/r40-data.js '{ code: c }); haltBy(e); return e; };' '{ code: c }); return e; };'
# OP9 停著的完全權限席不看有沒有停(r47_open_old_no_stops_rest)
k r40/r40-data.js '.then(() => { gate(); return window.r40stop.go(id, sent); });' '.then(() => { return window.r40stop.go(id, sent); });'
# OP10 丟掉可以再試的時間(r47_open_limited_says_when)
k r40/r40-data.js 'halt = { code: e.code, body: e.body };' 'halt = { code: e.code };'
# OP11 限次也寫成「前一位沒有確認」(r47_open_limited_says_when)
k r40/r40-data.js $'else if (TOUCH.test((e && e.code) || \'\')) halt = { code: e.code, body: e.body };' $'else if (TOUCH.test((e && e.code) || \'\')) halt = { code: \'halted\' };'
# OP12 不算次數的那一種寫成一般的(r47_open_reasons)
k r40/r40-data.js $'b.limit === \'uncounted\' ? when(' 'false ? when('
# OP13 送的當下才讀權限(r47_open_mode_at_press)
k r40/r40-data.js 'provider: a.brand, mode: md, persona_uid' $'provider: a.brand, mode: S.mode || \'safe\', persona_uid'
# OP14 重試改用現在的設定(r47_open_mode_at_press)
k r40/r40-data.js $'const md = (was && was.md) || S.mode || \'safe\';' $'const md = S.mode || \'safe\';'
# OP15 斷線重試換新的 idem_key(r47_open_lost_same_key)
k r40/r40-data.js $'ik: (was && was.lost && was.ik) || \'\'' $'ik: \'\''
# OP16 斷線寫成一般失敗(r47_open_lost_same_key)
k r40/r40-data.js 'e.lost = true; const o = S.open' 'const o = S.open'
# OP17 人離開了還叫窗(r47_open_left_no_window)
k r40/r40-data.js $'if (S !== me) throw Object.assign(new Error(\'left\'), { code: \'left\' });' ''
# OP18 不用指紋的也排隊走確認(r47_open_no_seat_not_open)
k r40/r40-data.js $'const newAsk = a.seat === \'new\' && md === \'dgrs\' && window.r40owner,' $'const newAsk = a.seat === \'new\' && window.r40owner,'
# OP19 共用的 act 把 202 一律當失敗(r47_open_other_202_ok)
k r40/r40-data.js $'    if (!r.ok) {\n      const c = j.reason || j.code' $'    if (!r.ok || r.status === 202) {\n      const c = j.reason || j.code'
# OP20 設定頁又寫成全都不用按指紋(r40_regen_equals_dist 先紅:shell.js 是產生的)
k r40/shell.js '<p>開完全權限的席位,每次都要按指紋。</p>' ''
# OP21 斷線的記號沒有跟著那一列(r47_open_lost_key_stays)
k r40/r40-data.js ', lost: !!(was && was.lost) });' ' });'
# OP22 斷線過的那位取消，就寫沒有開、拿掉那一列(r47_open_lost_key_stays)
k r40/r40-data.js 'e.code) && !o.lost) {' 'e.code)) {'
# OP23 500 internal 當成一般失敗(r47_open_internal_not_sure)
k r40/r40-data.js $'(e.status >= 500 && e.code === \'internal\')' 'false'
# OP24 不確定的那一位標題還寫沒有開成(r47_open_lost_key_stays)
k r40/r40-data.js $'notify(o.lost ? tr(\'不確定 {n} 有沒有開成\'' $'notify(false ? tr(\'不確定 {n} 有沒有開成\''
# OP25 409 還叫人在左邊按重試(r47_open_conflict_words)
k r40/r40-data.js $'e && e.code === \'idempotency_conflict\' ? o.err : ' ''
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r47-open202-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r47-open202-b58db: 全咬"
