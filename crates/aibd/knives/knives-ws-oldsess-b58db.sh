#!/usr/bin/env bash
# aib-knives: os=any
# r44 對話框接上一段 session(b58db 12-17,9ad07 急件 Andy「對話記錄全部消失」):刀照目標檔分，只錨 ws.js 的 oldMore / outItems / tlMore 與 ws.css、r40-i18n 那幾句
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# OS1 只接一段就停(r44_old_sessions_chain)
k ws.js "at = (i0 < 0 ? 0 : i0 + 1) + P.list.length;" "at = (i0 < 0 ? 0 : i0 + 1);"
# OS2 換版停的那段沒寫「換版接回」(r44_old_sessions_chain)
k ws.js "if (prev && OLD_SWAP.includes(prev.ended_by)) return" "if (false) return"
# OS3 換帳號沒寫「換帳號到 X」(r44_old_sessions_chain)
k ws.js "if (r) return (at ? at + ' ' : '') + '換帳號到 '" "if (false) return (at ? at + ' ' : '') + '換帳號到 '"
# OS4 舊 aibd(沒有分段路由)也去讀(r44_old_sessions_old_aibd)
k ws.js "    if (!segOn()) return 0;" "    if (false) return 0;"
# OS5 上一段沒畫出來(r44_old_sessions_drawn)
k ws.js "for (const g of P.list) { rows.push(...outItemsOf(seatId, g.o, g.sid));" "for (const g of []) { rows.push(...outItemsOf(seatId, g.o, g.sid));"
# OS6 換了一段還畫舊的接續(反方向;r44_old_sessions_drawn)
k ws.js "if (!o || !P || P.cur !== sid || !P.list.length) return cur;" "if (!o || !P || !P.list.length) return cur;"
# OS7 開頁沒先帶上一段(r44_old_sessions_hooked)
k ws.js "oldMore(S.mode).then((n) => { if (n) renderSoft(); }, () => {}); } // 開頁先帶上一段" "void 0; } // 開頁先帶上一段"
# OS8 捲到頂不接上一段(r44_old_sessions_hooked;實測先紅 seg_not_wired)
k ws.js "if (so && oldCan(key.slice(5))) return tlMoreOld(key); }" "}"
# OS9 分隔線那幾句不在翻譯表(r44_old_sessions_lang)
k r40/r40-i18n.js "    ['── {n} 換版接回 ──', [" "    ['── {n} 換版接回了 ──', ["
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-ws-oldsess-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-ws-oldsess-b58db: 全咬"
