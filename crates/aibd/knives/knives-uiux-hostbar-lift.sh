#!/usr/bin/env bash
# aib-knives: os=any
# 小電腦(主機列)不擋字(uiux 2D):錨 widgets/r40-slots.js、widgets/r40-widgets.css
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# UH1 改成數字數:第一行很短、第二行長也升(uiux_hostbar_first_line_only)
k r40/widgets/r40-slots.js "c.t < B.cov + 2 && c.b > B.top && c.r" "c.b > B.top && c.r"
# UH2 碰到了才升,升到一半字已經被蓋住(uiux_hostbar_rises_before_the_text)
k r40/widgets/r40-slots.js "? 14 : 0), lead: 60 };" "? 14 : 0), lead: 0 };"
# UH3 刪到剩幾個字就降,上上下下(uiux_hostbar_stays_up_and_stops_measuring)
k r40/widgets/r40-slots.js "((HB.up && !moved) || HB.touch(t, h))" "(HB.touch(t, h))"
# UH4 展開變寬沒有再看一次(uiux_hostbar_unfold)
k r40/widgets/r40-slots.js "HB.paint(); HB.sync('press'); setTimeout(() => HB.sync('press'), HB.look.ms + 60); return; }" "HB.paint(); return; }"
# UH5 換到另一席還照上一席的樣子(uiux_hostbar_seat_switch)
k r40/widgets/r40-slots.js "moved = id !== HB.upId;" "moved = false;"
# UH6 滑鼠正在用它,它自己跑掉(uiux_hostbar_in_use)
k r40/widgets/r40-slots.js "why !== 'press' && HB.using(w) ? 200 : " ""
# UH7 窄視窗升上去蓋住按鈕(uiux_hostbar_in_use)
k r40/widgets/r40-slots.js "&& HB.fits() && ((HB.up" "&& ((HB.up"
# UH8 置中時照靠左的位置算(uiux_hostbar_centred)
k r40/widgets/r40-slots.js "(HB.look.pos === 'c' ? w / 2 : 0)" "0"
# UH9 送出後一直停在上面(uiux_hostbar_down_when_cleared)
k r40/widgets/r40-slots.js "const w = !!t.value.trim() && HB" "const w = HB"
# UH10 送出後畫面重畫,慢慢降變成直接跳下來(uiux_hostbar_glides_through_redraws)
k r40/widgets/r40-slots.js "a.currentTime = at; m.a = a;" "m.a = a;"
# UH11 一直有新訊息時永遠降不下來(uiux_hostbar_glides_through_redraws)
k r40/widgets/r40-slots.js "if (!HB.upT) HB.upT = setTimeout" "clearTimeout(HB.upT); HB.upT = setTimeout"
# UH12 重畫以後蓋住「共同對話」那行字(uiux_hostbar_leaves_room_for_the_title)
k r40/widgets/r40-slots.js "? h.querySelector('.go') : null; HB.mark(h);" "? h.querySelector('.go') : null;"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-hostbar-lift: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-hostbar-lift: 全咬"
