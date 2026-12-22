#!/usr/bin/env bash
# aib-knives: os=any
# 已關閉的席位看得出來(uiux 2C):錨 r40-stop.js、r40-fold.js、shell.js、r40-aislots.js、r40-i18n.js、r40-extra.css、ws.js、chat-room40.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# UC1 還有程序占著位子也說已關閉(uiux_closed_state_table)
k r40/r40-stop.js "return { k: holds(x) ? 'dirty' : 'off'" "return { k: 'off'"
# UC2 剛開的那 20 秒寫成已關閉(uiux_closed_state_table)
k r40/r40-stop.js "< 20000 ? { k: 'on' }" "< 0 ? { k: 'on' }"
# UC3 不會在這台跑的 bot 席寫成已關閉(uiux_closed_state_table)
k r40/r40-stop.js "s.provider === 'claudebot' || s.provider === 'grokapi' || s.origin === 'legacy'" "s.origin === 'legacy'"
# UC4 只有一次讀不到就改口還不知道(uiux_unread_is_not_closed)
k r40/r40-stop.js "if (bad >= 2) return !o" "if (bad >= 1) return !o"
# UC5 一直讀不到還照舊說開著(uiux_unread_is_not_closed)
k r40/r40-stop.js "if (bad >= 2) return !o" "if (false) return !o"
# UC6 剛再啟動的還寫已關閉(uiux_restarted_is_open)
k r40/r40-stop.js "if (o) return r && r.none ? r : { k: 'on' };" "if (o) return r || { k: 'on' };"
# UC7 停不乾淨的在左欄變成已關閉(uiux_closed_list)
k r40/r40-stop.js "stop: s.dirty ? 'dirty' : 'ed', gone: true" "stop: 'ed', gone: true"
# UC8 沒有家的已關閉又混進閒置那一格(uiux_strip_closed_cell)
k r40/r40-aislots.js "if (tail[r]) tail[r].push(id); C[k]" "if (false) tail[r].push(id); C[k]"
# UC9 有家的已關閉沒有排到後面(uiux_strip_closed_cell)
k r40/r40-aislots.js "kind.filter(([, r]) => r !== 'off').concat(kind.filter(([, r]) => r === 'off')).map" "kind.map"
# UC10 外掛的開關和席位的已關閉用成同一個字(uiux_closed_four_languages)
k r40/r40-i18n.js "['已關閉', '.it .st', ['Off', 'オフ', '꺼짐']]" "['已關閉', '.it .none', ['Off', 'オフ', '꺼짐']]"
# UC11 只變灰、沒有斜線(uiux_closed_not_only_gray)
k r40/r40-extra.css '.sav.off:after,' '.sav.none:after,'
# UC12 對話框這次讀不到就當成一席都沒開(uiux_sessions_unread_kept)
k ws.js 'if (sessions && Array.isArray(sessions.sessions)) S.sessions = sessions.sessions;' 'S.sessions = (sessions && sessions.sessions) || [];'
# UC13 右邊那一排把已關閉的寫成閒置(uiux_strip_says_closed)
k r40/chat-room40.js "if(z==='off')return ['off','已關閉'];" ''
# UC14 重新整理以後,關掉的掉出自己的分類(uiux_closed_keeps_its_folder)
k r40/r40-fold.js "concat(window.r40stop && window.r40stop.gone ? window.r40stop.gone() : []);" "concat([]);"
# UC15 清單比分類夾晚讀到,關掉的留在最外面(uiux_closed_keeps_its_folder)
k r40/r40-fold.js "if (st.put) { st.put = false; sent.add('ai'); }" "st.put = false;"
# UC16 關掉的改了名字,畫面還是舊的(uiux_closed_renamed)
k r40/r40-stop.js "nm(s.code) || s.name, s.model, pj(s.id)" "s.model, pj(s.id)"
# UC17 讀不到的時候,左邊寫已關閉、右邊寫還不知道(uiux_unread_is_not_closed)
k r40/r40-stop.js "return !o && r && (r.k === 'off' || r.k === 'dirty') ? r : { k: 'unk' };" "return { k: 'unk' };"
# UC18 置頂的關掉了,別人拖到最上面就變成置頂(uiux_closed_pin_stays)
k r40/shell.js "x=>kOff(x)===z).length,I" "x=>true).length,r"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-closed-pages: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-closed-pages: 全咬"
