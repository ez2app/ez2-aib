#!/usr/bin/env bash
# aib-knives: os=any
# r40 雙擊頭像的面板(apps/web/dist/r40/r40-seat.js):面板上是這一席,鈕卻照抄自對話現在開著的那一席(2026-12-23 真機關錯人)。
# 每一把拿掉一道,要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面是守這一處的 reason。
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# SO1 標頭是別席的也照樣給鈕(r40_seat_panel_acts_on_another)
k r40/r40-seat.js 'return !B.length || (!!h && h !== code());' 'return !B.length || (!!h && h !== code() && false);'
# SO2 停的那一段是別席的也送(r40_seat_stop_not_asked another)
k r40/r40-seat.js "return !x || !x.seat_id ? NOT_READ : five(x.seat_id) === c ? '' : NOT_SAME;" "return !x || !x.seat_id ? NOT_READ : '';"
# SO3 讀不到是哪一席的也送(r40_seat_stop_not_asked unread)
k r40/r40-seat.js "return !x || !x.seat_id ? NOT_READ : five(x.seat_id) === c ? '' : NOT_SAME;" "return !x || !x.seat_id ? '' : five(x.seat_id) === c ? '' : NOT_SAME;"
# SO4 送出前不問(r40_seat_stop_not_asked)
k r40/r40-seat.js 'const stop = await own(kind, s, c);' "const stop = '';"
# SO5 面板開著時對話換了別席,照抄的鈕照樣按得到(r40_seat_copied_button_on_another)
k r40/r40-seat.js 'if (copied && copied.dataset.spa !== undefined && other()) {' 'if (copied && copied.dataset.spa !== undefined && false) {'
# SO6 停著的那一支讀完不把清單交回來:每一席都關不掉(r40_seat_power_act_shape、r40_seat_own_not_closed)
k r40/r40-stop.js 'load: () => load().then((ss) => { redraw(); return ss; }, () => null),' 'load: () => load().then(() => { redraw(); }, () => null),'
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-seat-own-1223: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-seat-own-1223: 全咬"
