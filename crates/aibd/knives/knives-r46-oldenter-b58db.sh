#!/usr/bin/env bash
# aib-knives: os=any
# r46 換版後點進先讀過的席,上一段自己出來(b58db 12-19;DESIGN-r46-oldsess-enter):錨 ws.js 的 oldMore / oldAuto / oldShow、tick、席視窗那一列
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# OE1 tick 讀完不補帶(r46_oldenter_wired)
k ws.js '{ await loadOut(S.mode); oldAuto(S.mode).catch(() => {}); }' '{ await loadOut(S.mode); }'
# OE2 已經帶過又帶(r46_oldenter_once)
k ws.js '|| (P0 && P0.cur === cur)) return 0;' ') return 0;'
# OE3 清空過、人停過的也自動帶(r46_oldenter_cleared_waits)
k ws.js 'if (auto && !OLD_SWAP.includes(want.ended_by)' 'if (false && !OLD_SWAP.includes(want.ended_by)'
# OE4 換帳號看錯邊(看上一段,不是換過去那一段)(r46_oldenter_relay_side)
k ws.js '!P.relay[newer.id || newer.session_id]) return 0;' '!P.relay[want.id || want.session_id]) return 0;'
# OE5 空的那一段不再往前(r46_oldenter_skips_empty)
k ws.js '|| !g || outItemsOf(seatId, g.o, g.sid).length) break;' '|| !g || true) break;'
# OE6 沒有次數上限(r46_oldenter_three_reads)
k ws.js 'const OLD_AUTO = 3;' 'const OLD_AUTO = 99;'
# OE7 一列都沒有就沒有鈕(r46_oldenter_button_without_rows)
k ws.js '${rows.length || oldShow(s.seat_id) ? tlCap(' '${rows.length ? tlCap('
# OE8 還在第一次讀就畫鈕,新席閃一下(r46_oldenter_no_flash)
k ws.js '&& (P.ss || P.err) && oldCan(seatId));' '&& oldCan(seatId));'
# OE9 清單讀失敗就沒有鈕(r46_oldenter_list_fail_keeps_button)
k ws.js '&& (P.ss || P.err) && oldCan(seatId));' '&& P.ss && oldCan(seatId));'
# OE10 讀失敗就當沒有更早的(r46_oldenter_list_fail_keeps_button)
k ws.js 'catch (e) { P.err = true; return 0; } finally { P.busy = false; }' 'catch (e) { P.err = true; P.done = true; return 0; } finally { P.busy = false; }'
# OE11 清單那次讀取沒有時限(r46_oldenter_brings)
k ws.js "const r = await segGet('/api/v1/seats/' + encodeURIComponent(seatId) + '/sessions')" "const r = await get('/api/v1/seats/' + encodeURIComponent(seatId) + '/sessions')"
# OE12 只看第一段的界線,往前就不看(r46_oldenter_stops_at_clear)
k ws.js 'if (auto && !OLD_SWAP.includes(want.ended_by)' 'if (auto && !P.list.length && !OLD_SWAP.includes(want.ended_by)'
# OE13 換帳號事件那次讀取沒有時限(r46_oldenter_relay_time_limit)
k ws.js "await evFirst('account.relay', true);" "await evFirst('account.relay');"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r46-oldenter-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r46-oldenter-b58db: 全咬"
