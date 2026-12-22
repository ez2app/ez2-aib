#!/usr/bin/env bash
# aib-knives: os=any
# 左下「功能」四頁的新畫面(外掛、佈景、SKILL、GitHub):錨 r40-four.js、r40-four.css、r40-look.js、r40-plug.js
# 每一把改壞一處,要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# FP1 開著卻沒在跑的當成正常,重新安裝不出現(r40_four_stuck_first)
k r40/r40-four.js "p.on === true && !runsOk(p)" "p.on === true && false"
# FP2 外掛自己寫的說明沒有跳脫(r40_four_escapes)
k r40/r40-four.js "sum = m ? t(m.s) : esc(P._pick(p, 'summary'));" "sum = m ? t(m.s) : P._pick(p, 'summary');"
# FP3 舊格式外掛一開始就全部攤開(r40_four_old_ones_folded)
k r40/r40-four.js "lo = S.leg || !!q;" "lo = true;"
# FP4 不認得的權限不寫出來(r40_four_untold_is_said)
k r40/r40-four.js "odd = W.filter((w) => !own(PERM, w));" "odd = [];"
# FP5 目錄裡沒有的也硬裝(r40_four_reinstall_not_listed)
k r40/r40-four.js "else if (!it || !it.supported) no(" "else if (false) no("
# FP6 開關檔讀不懂時照樣給開關(r40_four_switches_unread)
k r40/r40-four.js "canSet = p.on !== null && ST.d.switches_readable !== false;" "canSet = true;"
# FP7 一個都沒開時不推薦(r40_four_first_time)
k r40/r40-four.js "first = !all.some((p) => p.on === true) && !q;" "first = false;"
# FP8 換了佈景沒有退路(r40_four_theme_change)
k r40/r40-look.js "function set(L) { PREV = now(); save(L);" "function set(L) { save(L);"
# FP9 跟著電腦換深淺沒有真的套用(r40_four_theme_auto)
k r40/r40-look.js "    L = eff(L); size(L);" "    size(L);"
# FP10 看內容時不標出看不見的字元(r40_four_skill_read)
k r40/r40-four.js "  const plain = (s) => esc(s).replace(" "  const plain = (s) => esc(s).normalize().split('').join('') || esc(s).replace("
# FP11 後端不會的也給按鈕(r40_four_skill_old_backend)
k r40/r40-four.js "Array.isArray(c.acts) && c.acts.includes(a)); };" "true) || a !== ''; };"
# FP12 沒存過也說權杖存好了(r40_four_gh)
k r40/r40-four.js "saved = (n) => ST.saved.includes(n);" "saved = () => true;"
# FP13 圖示一直動(r40_four_icons)
k r40/r40-four.css ".r4m-plug{animation:r4k-plug 1.4s ease-in-out both}" ".r4m-plug{animation:r4k-plug 1.4s ease-in-out infinite}"
# FP14 四顆又浮在內容上面(r40_four_wired)
k r40/r40-four.css "body:has(#lbp.up .r4-dock) .lbst{display:none}" ""
# FP15 新畫面沒接上外掛頁(r40_four_stuck_first)
k r40/r40-plug.js "    if (window.r40four) return window.r40four.plug();" "    if (false) return window.r40four.plug();"
# FP16 裝完還沒在跑也說裝好了(r40_four_reinstall_not_running)
k r40/r40-four.js "fine = !!row && !stuck(row);" "fine = true;"
# FP17 關掉「跟著電腦」回不到原來的樣子(r40_four_theme_preview_off)
k r40/r40-look.js "else if (!L.ground && T0 !== null) {" "else if (false) {"
# FP18 檔案在外面被改過，換回舊版前沒有說(r40_four_skill_changed_outside)
k r40/r40-four.js "h = (D.r.external === true && V.length ?" "h = (false ?"
# FP19 確認過才斷掉的，也說沒有改到(r40_four_skill_not_sure)
k r40/r40-four.js "e && e.ticketed && code(e) !== 'changed'" "false"
# FP20 瀏覽器不給存就忘掉剛選的(r40_four_theme_no_storage)
k r40/r40-look.js "catch (e) { MEM = s;" "catch (e) { MEM = null;"
# FP21 關著的排程沒有說還留著幾個(r40_four_new_builtin)
k r40/r40-four.js "(nm === 'aib-schedule' && !on &&" "(false &&"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-four-pages: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-four-pages: 全咬"
