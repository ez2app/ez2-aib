#!/usr/bin/env bash
# aib-knives: os=any
# r45 空間面板：幾秒前量的、現在重量、自動清理還沒開放(b58db 12-17;Andy 21:50,9ad07 A):刀照目標檔分，錨 r40-space.js、aib-host.js、r40-chat-data.js、r40-i18n 那幾句
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# SP1 標題不寫幾秒前量的(r45_space_measured_ago)
k r40/widgets/r40-space.js "if (d) return '剩 ' + Math.round(d.g) + 'G · ' + ago(Math.max(0, Date.now() / 1000 - d.at));" ""
# SP2 量了很久也寫剛剛(r45_space_measured_ago)
k r40/widgets/r40-space.js "(s < 3 ? '剛剛量的' :" "(true ? '剛剛量的' :"
# SP3 打開面板不量(r45_space_measure_now)
k r40/widgets/r40-space.js "loadLim(); measure(false);" "loadLim();"
# SP4 開著時新的數字不跟著換(r45_space_measure_now)
k r40/widgets/r40-space.js "if (t) t.textContent = head(); });" "});"
# SP5 看不到頁面時「現在重量」不量(r45_space_measure_now)
k r40/r40-chat-data.js "if ((document.hidden && !force) || hostBusy) return false;" "if (document.hidden || hostBusy) return false;"
# SP6 空間面板的自動清理還能選(r45_space_auto_clean_closed)
k r40/widgets/r40-space.js $'${v === \'auto_clean\' ? \' disabled\' : dis}' '${dis}'
# SP7 主機面板的自動清理還能選(r45_space_auto_clean_closed)
k r40/widgets/aib-host/aib-host.js $'${v === \'auto_clean\' ? \' disabled\' : dis}' '${dis}'
# SP8 自動清理不寫還沒開放(r45_space_auto_clean_closed)
k r40/widgets/r40-space.js "auto_clean: '自動清理安全可清的(還沒開放)' };" "auto_clean: '自動清理安全可清的(要本人驗證)' };"
# SP9 標題那句沒翻(r45_space_lang)
k r40/r40-i18n.js "['剩 {n} · {m} 秒前量的'," "['剩 {n} · {m} 秒前量的(x)',"
# SP10 「自動清理」那句又寫成整個面板都不刪(手動清理會搬進垃圾桶、7 天後真的刪;afb95 M1;r45_space_auto_clean_closed)
k r40/widgets/r40-space.js "「自動清理」還沒開放：空間低於門檻時不會自動刪任何東西。</p>" "「自動清理」還沒開放：這一版不會刪任何東西。</p>"
# SP11 主機面板那一份也一樣(r45_space_auto_clean_closed)
k r40/widgets/aib-host/aib-host.js "但它還沒開放：空間低於門檻時不會自動刪任何東西，效果跟" "但這一版不會刪任何東西，效果跟"
# SP12 英文又寫成 deletes nothing(r45_space_m1_lang)
k r40/r40-i18n.js "but that is not open yet: nothing is deleted automatically when space runs low, so it works" "but this version deletes nothing, so it works"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-space-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-space-b58db: 全咬"
