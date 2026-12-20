#!/usr/bin/env bash
# aib-knives: os=any
# r47a 本人確認卡的標題(b58db 12-19;aeb5c 走查:暫時提權的卡印出 perm_raise_answer;9ad07「同類一次查完」):只錨 ws.js 的 FP_WHAT 那一段、r40-owner.js、r40-plug.js
# 每一把改壞一處,要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# FT1 暫時提權沒有標題,卡上說不出是哪一件(reason: r47_fp_every_act_has_a_title)
k ws.js '    perm_raise_answer: (b) => {' '    perm_raise_answer_x: (b) => {'
# FT2 別的動作少了標題(reason: r47_fp_every_act_has_a_title)
k ws.js '    provider_update: (b) =>' '    provider_update_x: (b) =>'
# FT3 沒有標題的動作又印內部代碼(reason: r47_fp_titles_four_languages)
k ws.js '    if (W[0] === type) W = [' '    if (W[0] === type && false) W = ['
# FT4 找不到那張卡就猜一個權限(reason: r47_fp_raise_unread_said)
k ws.js "? fpT(to) : fpT('noTo')" "? fpT(to) : fpT('dgrs')"
# FT5 不認得的這一位不說讀不到(reason: r47_fp_raise_unread_said)
k ws.js "(sid && seatById(sid) ? '' : fpT('noWho'))" "''"
# FT6 永久的寫成暫時(reason: r47_fp_raise_unread_said)
k ws.js "return [b.hold === 'always' ? fpT('raiseKeep'" "return [b.hold === 'never' ? fpT('raiseKeep'"
# FT7 外框那張驗證窗沒給標題又印內部代碼(reason: r47_fp_owner_window_no_code)
k r40/r40-owner.js "const o = { what: what || tr('做一件要你本人確認的事')" "const o = { what: what || type"
# FT8 外掛的動作又把內部代碼接在標題後面(reason: r47_fp_owner_window_no_code)
k r40/r40-plug.js "type, body || {}, '', [['外掛', d.title || d.id]])" "type, body || {}, (d.title || d.id) + ':' + type)"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r47-fptitle-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r47-fptitle-b58db: 全咬"
