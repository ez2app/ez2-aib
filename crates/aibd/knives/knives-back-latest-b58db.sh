#!/usr/bin/env bash
# aib-knives: os=any
# 「回到最新」新樣子(9ad07 q_9d7271ca;Andy 看過 FINAL-back-to-latest-9ad07-1217 定案;b58db r45):每一把改壞 apps/web/dist 一處,
# 要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條。
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# BL1 超過 99 照寫原數,膠囊被撐寬(r45_back_99_plus)
k ws.js "const num = n > 99 ? '99+' : String(n)," "const num = String(n),"
# BL2 自己在共同對話 / 對話串說的(.me)又算成新訊息(tl_reading_up_anchor_and_new_count)
k ws.js "const tlMine = (c) => c.classList.contains('mine') || c.classList.contains('me');" "const tlMine = (c) => c.classList.contains('mine');"
# BL3 單席窗也放頭像(只有一位,多餘;tl_new_by_last_three)
k ws.js "if (typeof S.tlKey === 'string' && S.tlKey.indexOf('seat:') === 0) return [];" ""
# BL4 頭像不只最近三位(tl_new_by_last_three)
k ws.js "    return by.slice(-3);" "    return by;"
# BL5 新訊息進來箭頭不點(r45_back_new_count_who_hop)
k ws.js "b.classList.add('hop'); } // 多了才點兩下" "} // 多了才點兩下"
# BL6 有新訊息時 aria-label 只寫「回到最新」,讀螢幕的人不知道有幾則(r45_back_new_count_who_hop)
k ws.js "b.setAttribute('aria-label', n > 0 ? uiW('tl_new_a').replace('{n}', num) : uiW('tl_end'));" "b.setAttribute('aria-label', uiW('tl_end'));"
# BL7 共同對話的列不帶是誰說的,頭像出不來(r45_back_three_places)
k ws.js "key, by: mine ? '' : m._seat, who:" "key, who:"
# BL8 「讀上一段」的箭頭朝下,跟「回到最新」看不出是一上一下(r45_back_more_same_family)
k ws.js "'M12 19V6M6 11.5l6-6 6 6'" "'M12 5v13M6 12.5l6 6 6-6'"
# BL9 減少動態時箭頭照樣點(r45_back_hop_twice_transform_only)
k ws.css "@media (prefers-reduced-motion:reduce){.aibback.new.hop>i svg{animation:none}}" ""
# BL10 箭頭一直點,不停(r45_back_hop_twice_transform_only)
k ws.css ".aibback.new.hop>i svg{animation:aibhop .5s ease 2}" ".aibback.new.hop>i svg{animation:aibhop .5s ease infinite}"
# BL11 往上捲離底不出現,要等新列(Andy 定案相反;tl_end_shown_when_scrolled_up)
k ws.js "t.classList.toggle('free', !!S.tlFree); //" "t.classList.toggle('free', !!S.tlFree && t.childElementCount > (S.tlFreeN || 0)); //"
# BL12 字寫死在膠囊底上,淺色 / 藍綠重點色看不清(r45_tl_end_capsule_contrast)
k ws.css "color:var(--gold-pale,#f0d68c);background:var(--gold-cap,#14110a);" "color:#f0d68c;background:var(--gold-cap,#14110a);"
# BL13 r40 共同對話那顆不數誰說的(r45_back_group_view)
k r40/r40-chat-data.js "fresh.map((m) => m.from_seat)); //" "[]); //"
# BL14 r40 共同對話那顆不是同一套樣子(r45_back_group_view)
k r40/chat-group40.js "dn.className='gz-dn aibback';" "dn.className='gz-dn';"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-back-latest-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-back-latest-b58db: 全咬"
