#!/usr/bin/env bash
# 席的對話窗收合(39ac5 12-07;5b560 q_7d4c4f073b44b769,Andy 同意):它說的每一段是一張卡,最新一段展開、舊的收;
# 席在跑時全收,只留「在跑」那一列;「最新」在全部列上判(只畫最近 200 列之前);點開 / 收起記在 S.msgOpen。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, sf_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# F1 每段都開(不收)
kf ws.js "    return rows.map((r) => (r.mk ? r.mk(r.key === newest ? O[r.key] !== false : O[r.key] === true) : r.h));" "    return rows.map((r) => (r.mk ? r.mk(true) : r.h));"
# F2 在跑時沒全收(最新一段照開)
kf ws.js "    if (!busy) for (let i = rows.length - 1; i >= 0; i--) if (rows[i].key) { newest = rows[i].key; break; }" "    for (let i = rows.length - 1; i >= 0; i--) if (rows[i].key) { newest = rows[i].key; break; }"
# F3 新一段進來,原本最新那段沒收回
kf ws.js "    if (was[scope] && was[scope] !== newest) { delete O[was[scope]]; if (newest) delete O[newest]; }" ""
# F4 點開的舊段不記(只看是不是最新)
kf ws.js "r.key === newest ? O[r.key] !== false : O[r.key] === true" "r.key === newest"
# F5 席窗沒接收合(還是直接畫)
kf ws.js "tlCap('seat:' + s.seat_id, seatFold(rows, 'seat:' + s.seat_id))" "tlCap('seat:' + s.seat_id, rows.map((r) => r.h))"
# F6 它說的話不是卡(沒有 data-mkey,點不開也收不起)
kf ws.js "<div class=\"msg out\${open ? '' : ' fold'}\" data-mkey=\"\${esc(key)}\">" "<div class=\"msg out\${open ? '' : ' fold'}\">"
# F7 收起來的那一行沒有開頭幾個字
kf ws.js "<span class=\"msg-pv\">\${esc(pv)}</span><span class=\"msg-tm\">\${tfs(at, null, false)}</span>" "<span class=\"msg-tm\">\${tfs(at, null, false)}</span>"
# F8 同一則裡兩段字用同一個鍵(一段開、另一段跟著開)
kf ws.js "const key = 'o:' + (it.event_id || it.sequence || it.occurred_at) + ':' + ci," "const key = 'o:' + (it.event_id || it.sequence || it.occurred_at),"
