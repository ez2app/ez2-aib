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
k r40/widgets/r40-slots.js "B.lead = Math.min(60 + HB.num('--hb-rise', 4000) * .035, cap)" "B.lead = 0"
# UH3 邊界上一個字一個字打、刪,上上下下(uiux_hostbar_no_flicker_at_the_edge)
k r40/widgets/r40-slots.js "(on ? Math.min(56, cap * .7) : 0)" "0"
# UH4 展開變寬沒有再看一次(uiux_hostbar_unfold)
k r40/widgets/r40-slots.js "HB.paint(); HB.sync('press'); return; }" "HB.paint(); return; }"
# UH5 換到另一席還照上一席的樣子(uiux_hostbar_seat_switch)
k r40/widgets/r40-slots.js "moved = id !== HB.upId;" "moved = false;"
# UH6 滑鼠正在用它,它自己跑掉(uiux_hostbar_in_use)
k r40/widgets/r40-slots.js "why !== 'press' && HB.using(w) ? 200 : " ""
# UH7 窄視窗升上去蓋住按鈕(uiux_hostbar_in_use)
k r40/widgets/r40-slots.js "HB.flat = w && !HB.fits();" "HB.flat = false;"
# UH8 置中時照靠左的位置算(uiux_hostbar_centred)
k r40/widgets/r40-slots.js "HB.look.pos === 'c' ? w / 2 : HB.look.pos" "false ? 0 : HB.look.pos"
# UH9 送出後一直停在上面(uiux_hostbar_down_after_send)
k r40/widgets/r40-slots.js "const w = !!t.value.trim() && HB" "const w = HB.up || HB"
# UH10 送出後畫面重畫,慢慢降變成從頭來(uiux_hostbar_glides_through_redraws)
k r40/widgets/r40-slots.js "a.currentTime = at; m.a = a;" "m.a = a;"
# UH11 一直有新訊息時永遠降不下來(uiux_hostbar_glides_through_redraws)
k r40/widgets/r40-slots.js "if (!HB.upT) HB.upT = setTimeout" "clearTimeout(HB.upT); HB.upT = setTimeout"
# UH12 重畫以後蓋住「共同對話」那行字(uiux_hostbar_leaves_room_for_the_title)
k r40/widgets/r40-slots.js "? h.querySelector('.go') : null; HB.mark(h);" "? h.querySelector('.go') : null;"
# UH13 走到一半反過來,深淺從頭跳(uiux_hostbar_turns_back_midway)
k r40/widgets/r40-slots.js "op = HB.fd ? Number(c.opacity) : HB.up && !HB.seen ? faint : 1;" "op = HB.up && !HB.seen ? faint : 1;"
# UH14 升上去沒有變淡(uiux_hostbar_turns_back_midway)
k r40/widgets/r40-slots.js "to: w && !HB.seen ? faint : 1, ms, ease" "to: 1, ms, ease"
# UH15 滑鼠移上去還是淡的,看不清楚(uiux_hostbar_clear_while_used)
k r40/widgets/r40-slots.js "to: s ? 1 : HB.num('--hb-faint', .3)" "to: HB.num('--hb-faint', .3)"
# UH16 有電腦連不上也一起藏掉(uiux_hostbar_trouble_stays_visible)
k r40/widgets/r40-slots.js "on = HB.up && !HB.seen && n > 0;" "on = false;"
# UH17 減少動態效果還是滑過去(uiux_hostbar_reduced_motion)
k r40/widgets/r40-slots.js "ease: low ? (w ? 'steps(1,end)' : 'steps(1,start)') : " "ease: "
# UH18 視窗變寬以後還留在原地(uiux_hostbar_window_got_wider)
k r40/widgets/r40-slots.js "(!w || HB.flat !== HB.fits())" "true"
# UH19 按 ＋ 打不開設定(uiux_hostbar_plus_still_opens)
k r40/widgets/r40-slots.js "HB.side = Math.round(" "HB.room = Math.round("
# UH20 重畫一次多疊一段動畫,停不掉(uiux_hostbar_glides_through_redraws)
k r40/widgets/r40-slots.js "if (!m) continue; if (m.a) m.a.cancel(); const at" "if (!m) continue; const at"
# UH21 演到一半換席,舊的還在滑(uiux_hostbar_no_leftovers)
k r40/widgets/r40-slots.js "if (moved && (HB.mv || HB.fd)) { stop(); return HB.lift(w, true); }" ""
# UH22 收合、展開一下子就到，不是慢進慢出(uiux_hostbar_fold_every_frame)
k r40/widgets/r40-slots.js "(.5 - Math.cos(Math.PI * p) / 2)" "Math.min(1, p * 4)"
# UH23 寬度和大小各走各的，中途切到卡(uiux_hostbar_fold_every_frame)
k r40/widgets/r40-slots.js "(-16 - (1 - z) * HB.fW)" "(-16 - (1 - z * z) * HB.fW)"
# UH24 放不下時切到半台(uiux_hostbar_fold_whole_hosts)
k r40/widgets/r40-slots.js "Math.floor((HB.mw - rest - 8 + gap) / HB.pitch)" "(HB.mw - rest - 8 + gap) / HB.pitch"
# UH25 太窄時展開什麼都看不到(uiux_hostbar_fold_whole_hosts)
k r40/widgets/r40-slots.js ": Math.max(1, Math.min(n, Math.floor(" ": Math.max(0, Math.min(n, Math.floor("
# UH26 縮小時沒有跟著變淡(uiux_hostbar_fold_fades_together)
k r40/widgets/r40-slots.js "Math.max(0, Math.min(1, (k - .12) / .76))" "1"
# UH27 走到一半再按，從頭跳(uiux_hostbar_fold_turns_back)
k r40/widgets/r40-slots.js "HB.fx = { from: HB.fk, to," "HB.fx = { from: 1 - to, to,"
# UH28 展開完才發現會擋字(uiux_hostbar_fold_looks_ahead)
k r40/widgets/r40-slots.js "return HB.fx ? Math.max(w, w + " "return false ? Math.max(w, w + "
# UH29 收合完沒有再看一次，該降沒降(uiux_hostbar_fold_looks_ahead)
k r40/widgets/r40-slots.js "HB.pose(); HB.whole(); HB.sync('wait');" "HB.pose(); HB.whole();"
# UH30 展開完，滑鼠下面那台突然放大(uiux_hostbar_fold_calm)
k r40/widgets/r40-slots.js "if (HB.byMouse && r.matches(':hover')) r.classList.add('rest');" ""
# UH31 減少動態效果還是縮放(uiux_hostbar_fold_calm)
k r40/widgets/r40-slots.js "const low = reduced(), z = low ? 1 : k;" "const low = reduced(), z = k;"
# UH32 走完了還一直叫(uiux_hostbar_fold_closes)
k r40/widgets/r40-slots.js "return void RAF.delete(HB.fR);" "return;"
# UH33 收好的主機鍵盤還停得到(uiux_hostbar_fold_look)
k r40/widgets/r40-widgets.css "overflow:hidden;visibility:hidden}" "overflow:hidden}"
# UH34 主機大小調過，一開始動就跳一段(uiux_hostbar_fold_no_jump_at_the_ends)
k r40/widgets/r40-slots.js "(px(C(f.children[0]).width) || f.children[0].offsetWidth)" "f.children[0].offsetWidth"
# UH35 視窗很窄，按一下展開左邊先跳出來(uiux_hostbar_fold_no_jump_at_the_ends)
k r40/widgets/r40-slots.js "const shut = Math.max(HB.mw, Math.ceil(rest));" "const shut = HB.mw;"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-hostbar-lift: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-hostbar-lift: 全咬"
