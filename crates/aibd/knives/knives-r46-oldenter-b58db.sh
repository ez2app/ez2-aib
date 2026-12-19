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
# OE2 每次 tick 又往前一次(r46_oldenter_once_per_session)
k ws.js 'if (id() !== cur || (P && P.auto)) return 0;' 'if (id() !== cur) return 0;'
# OE3 清空過、人停過的也自動帶(r46_oldenter_cleared_waits)
k ws.js 'if (auto && !OLD_SWAP.includes(want.ended_by)' 'if (false && !OLD_SWAP.includes(want.ended_by)'
# OE4 換帳號看錯邊(看上一段,不是換過去那一段)(r46_oldenter_relay_side)
k ws.js '!P.relay[newer.id || newer.session_id]) return 0;' '!P.relay[want.id || want.session_id]) return 0;'
# OE5 空的那一段不再往前(r46_oldenter_skips_empty)
k ws.js '|| !P || seen(P)) break;' '|| !P || true) break;'
# OE6 沒有次數上限(r46_oldenter_three_reads)
k ws.js 'const OLD_AUTO = 3;' 'const OLD_AUTO = 99;'
# OE7 一列都沒有就沒有鈕(r46_oldenter_button_without_rows)
k ws.js '${rows.length || oldShow(s.seat_id) ? tlCap(' '${rows.length ? tlCap('
# OE8 還在第一次讀就畫鈕,新席閃一下(r46_oldenter_no_flash)
k ws.js '&& (P.ss || P.err) && oldCan(seatId));' '&& oldCan(seatId));'
# OE9 清單讀失敗就沒有鈕(r46_oldenter_list_fail_keeps_button)
k ws.js '&& (P.ss || P.err) && oldCan(seatId));' '&& P.ss && oldCan(seatId));'
# OE10 讀失敗就當沒有更早的(r46_oldenter_list_fail_keeps_button)
k ws.js 'catch (e) { P.err = true; return 0; } finally' 'catch (e) { P.err = true; P.done = true; return 0; } finally'
# OE11 清單那次讀取沒有時限(r46_oldenter_brings)
k ws.js "const r = await segGet('/api/v1/seats/' + encodeURIComponent(seatId) + '/sessions')" "const r = await get('/api/v1/seats/' + encodeURIComponent(seatId) + '/sessions')"
# OE12 只看第一段的界線,往前就不看(r46_oldenter_stops_at_clear)
k ws.js 'if (auto && !OLD_SWAP.includes(want.ended_by)' 'if (auto && !P.list.length && !OLD_SWAP.includes(want.ended_by)'
# OE13 換帳號事件那次讀取沒有時限(r46_oldenter_relay_time_limit)
k ws.js "await evFirst('account.relay', true);" "await evFirst('account.relay');"
# OE14 開頁那條路只帶到空的一段,就不接著往前(r46_oldenter_goes_on_after_open)
k ws.js 'if (P) { P.auto = true; if (P.err || seen(P)) return 0; i = 1; }' 'if (P) return 0;'
# OE15 內文斷在半路當成沒有更早的(r46_oldenter_cut_body)
k ws.js "if (!r || !Array.isArray(r[k])) throw new Error('cut'); return r[k];" "return (r && r[k]) || [];"
# OE16 讀到一半換了一段還接著讀(r46_oldenter_changed_midway)
k ws.js 'if (!k || id() !== cur || !P || seen(P)) break;' 'if (!k || !P || seen(P)) break;'
# OE17 開頁那次帶到的有字,還往前多讀一段(r46_oldenter_one_is_enough;先紅 r46_oldenter_once_both_ways)
k ws.js 'if (P.err || seen(P)) return 0; i = 1; }' 'if (P.err) return 0; i = 1; }'
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r46-oldenter-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r46-oldenter-b58db: 全咬"
