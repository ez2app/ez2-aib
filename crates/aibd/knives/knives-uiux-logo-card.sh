#!/usr/bin/env bash
# aib-knives: os=any
# 專案下面的 LOGO、LOGO 小卡(uiux 2A、2B):錨 r40-card.js、r40-sort.js、shell.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# UL1 讀不到狀態時照抄左欄的「閒置中」(uiux_card_unknown_says_so)
k r40/r40-card.js "d.run === 'unk' ? un('st')" "false ? un('st')"
# UL2 AI 寫的字沒有跳脫(uiux_card_escapes)
k r40/r40-card.js '>${esc(x.v)}</dd>' '>${x.v}</dd>'
# UL3 已關閉的還寫它在做事(uiux_card_states)
k r40/r40-card.js "d.arch || d.run === 'off' ? { k: 'doing'" "d.arch ? { k: 'doing'"
# UL4 LOGO 換成另一種排法,跟下一步勾好的對不上(uiux_logos_are_the_next_step)
k r40/shell.js "x[1][1]<y[1][1]?1:x[1][1]>y[1][1]?-1:0).map(" "x[1][1]<y[1][1]?-1:x[1][1]>y[1][1]?1:0).map("
# UL5 點一個 LOGO,別人照樣先勾好(uiux_logo_picks_only_that_one)
k r40/shell.js "||(S.only&&S.only[x.pid]&&S.only[x.pid]!==a.u))continue;" ")continue;"
# UL6 只有舊席位的專案寫成沒有人做過(uiux_logo_row_words)
k r40/r40-card.js "const say = old ? " "const say = false ? "
# UL7 Copilot 沒有用量也編一句(uiux_card_quota)
k r40/r40-sort.js "return NO_READ.includes(pv) ? w('noRead') : '';" "return w('h5') + ' 0%';"
# UL8 快用完的是每週那一段,卻只說 5 小時(uiux_card_quota)
k r40/r40-sort.js "week.used_pct >= 85 && " "false && "
# UL9 有小卡時按 Esc,連下面的窗一起關(uiux_card_shows_and_goes)
k r40/r40-card.js "&& EL) { e.preventDefault(); e.stopImmediatePropagation(); off(); }" "&& EL) { off(); }"
# UL10 手機按住看小卡,放開變成按下去(uiux_card_long_press)
k r40/r40-card.js "if (!ATE) return; ATE = false; e.preventDefault(); e.stopImmediatePropagation();" "if (!ATE) return; ATE = false;"
# UL11 小卡擋住滑鼠(uiux_card_everywhere)
k r40/r40-extra.css "box-shadow:0 6px 18px rgba(0,0,0,.45);pointer-events:none" "box-shadow:0 6px 18px rgba(0,0,0,.45)"
# UL12 兩個專案都有的那一位,被另一個專案的「只選一位」蓋掉(uiux_logo_two_projects)
k r40/shell.js "else if(!hit(R[i])&&hit(x))R[i]=x" ""
# UL13 權限改過了,小卡還寫舊的(uiux_card_fresh_permission)
k r40/r40-card.js "mode: (f && f.mode) || (s && s.mode)" "mode: (s && s.mode) || (f && f.mode)"
# UL14 LOGO 重畫不見了,小卡還留著(uiux_card_not_left_behind)
k r40/r40-card.js "if (EL && !EL.isConnected) off(); if" "if"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-logo-card: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-logo-card: 全咬"
