#!/usr/bin/env bash
# aib-knives: os=any
# r44 左欄運作中的 AI 緩緩往上(b58db 12-17,Andy 19:5x;9ad07 派):刀照目標檔分，只錨 r40-heat.js 與 shell.js 的 S53h、r40-data 載入那一行
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# HT1 太頻繁：不等 30 秒(r44_heat_rules 先紅;r44_heat_not_too_often 也守)
k r40/r40-heat.js "const nextAt = (last, now) => (last ? Math.max(now, last + GAP) : now);" "const nextAt = (last, now) => now;"
# HT2 30 秒內的變化各排一次(r44_heat_not_too_often)
k r40/r40-heat.js "function plan() { if (t || !want) return;" "function plan() { if (!want) return;"
# HT3 等你回 / 閒著也算運作中(r44_heat_rules)
k r40/r40-heat.js "!['idle', 'wait', 'off', 'unk']" "!['idle', 'off', 'unk']"
# HT4 滑鼠在左欄上也換(r44_heat_does_move)
k r40/r40-heat.js "if (!want || held()) return;" "if (!want) return;"
# HT5 滑鼠離開左欄不再排，等著的就一直不換(r44_heat_does_move)
k r40/r40-heat.js "if (w && !(e.relatedTarget && w.contains(e.relatedTarget))) plan();" "if (false) plan();"
# HT6 shell 不照熱度排(shell.js 產生檔，先紅在 r40_regen_equals_dist;r44_heat_sort)
k r40/shell.js "||(p.endsWith('#ai')&&window.__r40Heat?" "||(false&&window.__r40Heat?"
# HT7 r40-data 沒載這支(r44_heat_sort)
k r40/r40-data.js "    ht.src = 'r40-heat.js';" "    ht.src = '';"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-heat-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-heat-b58db: 全咬"
