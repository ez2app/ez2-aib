#!/usr/bin/env bash
# aib-knives: os=unix
# 「你」的圓框改冠(39ac5 12-08;5b560 q_9a211f2c,樣稿 r16):國王 / 女王兩款,沒選 = 輪播;冠款存本機、在佈景頁選;滑過看名字(聯絡人自己那列,沒有就「你」四語)。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, crown_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# C1 存的冠款不驗(什麼字都當 data-crown)
kf ws.js "return (S.youCrown = /^(king|queen|auto)\$/.test(v) ? v : 'auto'); }" "return (S.youCrown = v || 'auto'); }"
# C2 沒選時不輪播(預設國王)
kf ws.js "/.test(v) ? v : 'auto'); }" "/.test(v) ? v : 'king'); }"
# C3 名字沒逸出(聯絡人名字當 HTML)
kf ws.js 'aria-label="${esc(nm)}">${YOU_K}${YOU_Q}<span class="tip">${esc(nm)}</span>' 'aria-label="${nm}">${YOU_K}${YOU_Q}<span class="tip">${nm}</span>'
# C4 共同對話裡的「你」沒換成冠
kf ws.js "const who = mine ? youBadge() : \`\${logo(sOf(p.from_seat), 'sm')}" "const who = mine ? '<span class=\"lg sm you\">你</span>' : \`\${logo(sOf(p.from_seat), 'sm')}"
# C5 不看聯絡人自己那列的名字
kf ws.js "S.meName = me && typeof me.name === 'string' && me.name.trim() ? me.name.trim().slice(0, 40) : '';" "S.meName = '';"
# C6 佈景頁沒有選冠那一列
kf ws.js "return tabs + bar + built + extra + crownRow + " "return tabs + bar + built + extra + "
# C7 點選了不記住
kf ws.js "try { localStorage.setItem(YOU_CROWN_KEY, S.youCrown); } catch (e) {} return render(); }" "return render(); }"
# C8 選了一款兩款都出現
kf ws.css '.lg.you[data-crown="king"] .crn.crk,.lg.you[data-crown="queen"] .crn.crq,' '.lg.you[data-crown="king"] .crn,.lg.you[data-crown="queen"] .crn,'
# C9 減少動態時照樣淡入淡出
kf ws.css '@media (prefers-reduced-motion:reduce){.lg.you[data-crown="auto"] .crn{animation-duration:16s;animation-timing-function:steps(1,end)}}' ''
# C10 冠的 class 又叫 k(撞到按鈕的 .k 樣式,國王冠變灰底)
kf ws.js '<svg class="crn crk" viewBox' '<svg class="crn k" viewBox'
# C11 輪播沒有動畫(只見國王)
kf ws.css '.lg.you[data-crown="auto"] .crn.crq{animation:youCrQ 8s ease-in-out infinite}' ''
# C12 閒置時國王冠的輪播沒停(aeb5c REVIEW-fold-crown N1)
kf ws.css 'html.calm .lg.you[data-crown="auto"] .crn.crk{animation-play-state:paused!important}' ''
# C13 閒置時女王冠的輪播沒停(aeb5c REVIEW-fold-crown N1)
kf ws.css 'html.calm .lg.you[data-crown="auto"] .crn.crq{animation-play-state:paused!important}' ''
