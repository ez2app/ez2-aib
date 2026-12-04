#!/usr/bin/env bash
# 6770f 頁面待辦 16 / 17(ebab8 12-03 23:09 派;fc7f9 FINDING-seatopen-settings-changed、FINDING-seatopen-403):
# 開席被拒 project_settings_changed 給白話、變了哪些、錯誤卡直接給重新登記鈕(展開存哪裡、預填);
# 指紋限流時開 / 登記鈕停到 aibd 給的時刻、寫下兩個時刻、按之前就寫還剩幾次。
# A2 / A4(c2f0b FINDINGS-andywin-nowin):Windows 上說窗可能在工作列;被撤的配對照 aibd 給的原因與時刻說。
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red. 每把都跑、最後彙總。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
# PL1 限流時刻沒記下(鈕不停)
k 'try { r = await act(type, body); } catch (e) { fpLimSee(e); throw e; }' 'try { r = await act(type, body); } catch (e) { throw e; }'
# PL2 已過的時刻也停鈕
k 'const at = Number(b.retry_at) * 1000; if (!Number.isFinite(at) || at <= Date.now()) return;' 'const at = Number(b.retry_at) * 1000; if (!Number.isFinite(at)) return;'
# PL3 同一刻兩格不寫「可按 2 次」
k 'const fpLimWhen = (H) => (H.length > 1 && H[1] === H[0] ?' 'const fpLimWhen = (H) => (false ?'
# PL4 沒說限流中按了也不會跳
k 'fpLimWhen(H) + '\'';這段時間按了也不會跳出確認'\''' 'fpLimWhen(H) + '\'''\'''
# PL5 開鈕不停
k 'const lim = !A.busy && A.mode === '\''dgrs'\'' && fpLimOn();' 'const lim = false && !A.busy && A.mode === '\''dgrs'\'' && fpLimOn();'
# PL6 登記鈕不停
k 'data-addrs="1" ${F.busy || fpLimOn() ? '\''disabled'\'' : '\'''\''}>' 'data-addrs="1" ${F.busy ? '\''disabled'\'' : '\'''\''}>'
# PL7 不是要指紋的模式也寫還剩幾次
k 'if (!A || !T || !(A.mode === '\''dgrs'\'' || A.repoF)' 'if (!A || !T || !(true || A.repoF)'
# PS1 aibd 的 ? (說不出變了哪個)當檔名印
k '.map(String).filter((x) => x && x !== '\''?'\'').slice(0, 8)' '.map(String).filter((x) => x).slice(0, 8)'
# PS2 重新登記鈕不預填路徑
k 'S.add.repoF = { name: P.name || '\'''\'', path: P.path || '\'''\'' };' 'S.add.repoF = { name: P.name || '\'''\'', path: '\'''\'' };'
# PS3 addErr 400 不查 REPO_WHY、印原始碼
k ': (typeof fpSay === '\''function'\'' ? fpSay : (t) => t)(REPO_WHY[why] || '\'''\'') || '\''AIB 拒絕了這個動作('\'' + why + '\'')'\'';' ': '\''AIB 拒絕了這個動作('\'' + why + '\'')'\'';'
# PS4 開席被拒不記下重新登記卡
k 'A.psc = body0 && body0.repo ? pscOf(e, body0.repo) : null;' 'A.psc = null;'
# PS5 本人確認卡沒有這個碼的白話
k 'project_settings_changed: ['\''倉裡的專案設定' 'project_settings_changed_x: ['\''倉裡的專案設定'
# PS6 捲到某一列時被底部固定橫條蓋住
kc '.adlg.ap{scroll-padding-bottom:84px}' '.adlg.ap{}'
# PA1 被撤的配對不照原因說
k 'msg: pairEndMsg(e, '\''這個配對已失效,請重新輸入配對碼'\'')' 'msg: '\''這個配對已失效,請重新輸入配對碼'\'''
# PA2 限流不寫幾點可再開
k '(/^\d\d:\d\d:\d\d$/.test(t) ? '\'';'\'' + t.slice(0, 5) + '\'' 後再打開一次 AIB'\''' '(false ? '\'';'\'' + t.slice(0, 5) + '\'' 後再打開一次 AIB'\'''
# PA3 時刻那句不翻
k '[[/;(\d\d:\d\d) 後再打開一次 AIB/g,' '[[/;(\d\d:\d\d) 後再打開一次 AIBx/g,'
# WA1 本人確認卡在 Windows 不說窗在哪找
k ''\''沒看到視窗?看工作列的「Windows 安全性」或按 Alt+Tab。'\'' : '\'''\''}</div>' ''\'''\'' : '\'''\''}</div>'
# WA2 配對等待那行在 Windows 不說窗在哪找
k '(left > 0 ? '\''(還有 '\'' + left + '\'' 秒)'\'' : '\'''\'') + '\'';沒看到視窗?看工作列的「Windows 安全性」或按 Alt+Tab'\'' : kk === '\''touch_id'\''' '(left > 0 ? '\''(還有 '\'' + left + '\'' 秒)'\'' : '\'''\'') : kk === '\''touch_id'\'''
# PL8 限流時刻只認 next_hms(Windows 沒 date 就整句空,c2f0b M1)
k 'b && Array.isArray(b.next_at) ? b.next_at.map(' 'false ? b.next_at.map('
# PL9 限流那句只認 retry_hms
k 'if (rs === '\''pair_touch_limited'\'') { const t = ' 'if (rs === '\''pair_touch_limited'\'') { const t = String(b.retry_hms || '\'''\''), t0 = '
# PA4 被撤配對的時刻只認 *_hms
k 'H = Array.isArray(b.next_at) ? b.next_at.map(ep)' 'H = false ? b.next_at.map(ep)'
# PS7 卡片不說這次有沒有用到指紋(fc7f9 N3)
k 'asked: typeof b.fingerprint_asked === '\''boolean'\'' ? b.fingerprint_asked : null' 'asked: null'
# PA5 Windows 逾時不說窗在哪找(c2f0b N3)
k 'if (PAIR_END_WIN.includes(rs) && typeof fpWin === '\''function'\'' && fpWin())' 'if (false && PAIR_END_WIN.includes(rs) && typeof fpWin === '\''function'\'' && fpWin())'
# SO1 Hello 舊窗還開著(owner_window_still_open)不說，落泛用「配對已失效」(08de5 FINDING-andywin-pair-hello-still-open,3e53b M)
k 'owner_window_still_open: '\''有一個確認視窗還開著' 'zz_still_open: '\''有一個確認視窗還開著'
# SO2 窗還開著時 Windows 不說去哪找
k 'const PAIR_END_WIN = ['\''pair_touch_timeout'\'', '\''owner_window_still_open'\'', '\''pair_touch_busy'\''];' 'const PAIR_END_WIN = ['\''pair_touch_timeout'\'', '\''pair_touch_busy'\''];'
# SO3 忙(pair_touch_busy)時 Windows 不說去哪找
k ''\''owner_window_still_open'\'', '\''pair_touch_busy'\''];' ''\''owner_window_still_open'\''];'
# SO4 Mac 也印 Windows 安全性的找窗句
k 'if (PAIR_END_WIN.includes(rs) && typeof fpWin === '\''function'\'' && fpWin())' 'if (PAIR_END_WIN.includes(rs))'
if [ -n "$KNIFE_MISS" ]; then echo "knives-pagelim-6770f: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-pagelim-6770f: 全咬"
