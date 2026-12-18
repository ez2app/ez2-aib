#!/usr/bin/env bash
# aib-knives: os=any
# 斜線清單:選到的那一列捲進來時不被底下那行提示蓋住(39ac5;r45 終版 Windows 走查看到)。只錨 ws.css。
# 改壞要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;守的那一條是 slash_lit_row_clear_of_hint。
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# SH1 清單沒有留底下那行提示的高度(slash_lit_row_clear_of_hint)
k ws.css '.slpop{scroll-padding-bottom:calc(11px + 19px*var(--fz,1))}' '.slpop{}'
# SH2 留的高度比提示行矮(slash_lit_row_clear_of_hint)
k ws.css '.slpop{scroll-padding-bottom:calc(11px + 19px*var(--fz,1))}' '.slpop{scroll-padding-bottom:calc(11px + 12px*var(--fz,1))}'
# SH3 留的高度又寫死、不跟著字的大小(選「大」或自訂 22 時最後一列又被蓋住;slash_lit_row_clear_of_hint)
k ws.css '.slpop{scroll-padding-bottom:calc(11px + 19px*var(--fz,1))}' '.slpop{scroll-padding-bottom:30px}'
# SH4 清單沒有自己的層,又被外框那層半透明的底蓋暗(slash_list_above_frame_tint)
k ws.css '.box.ctr:has(>.fr)>.slpop,.box.ctr:has(>.fr)>.atpop{position:relative;z-index:1}' '.box.ctr:has(>.fr)>.slpop,.box.ctr:has(>.fr)>.atpop{position:static}'
if [ -n "$KNIFE_MISS" ]; then echo "knives-slash-hint-39ac5: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
