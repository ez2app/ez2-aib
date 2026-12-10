#!/usr/bin/env bash
# aib-knives: os=any
# CB1–CB17 (aeb5c 12-09, r9-2; Andy MOCK-cmdbar): the seat window's 「常用指令」 — four built-ins (click = send now, green 「✓ 已送出」
# for 3 s) plus favourites given a short name and pinned (click = put the text in the input, never sent); hovering shows the first 5
# and ⌥1–⌥5; short names / pins / order are kept by aibd (fav_edit abbr / pinned, fav_pin_order, 18992 12-09) or, on an AIB without
# them, only on this page with a line saying a reload clears them.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# CB1 pinned favourites keep the order they were added in, not the one set (red on cmd_items_order)
k apps/web/dist/ws.js 'filter((f) => f.pinned).sort((a, b) => (a.pin_order || 0) - (b.pin_order || 0));' 'filter((f) => f.pinned).sort((a, b) => 0);'
# CB2 the 8 limit counts UTF-16 units, an emoji name of 8 is refused (red on cmd_abbr_len_not_chars)
k apps/web/dist/ws.js 'if ([...a].length > CMD_ABBR_MAX)' 'if (a.length > CMD_ABBR_MAX)'
# CB3 「DD」 and 「dd」 both allowed (red on cmd_abbr_dup_not_caught)
k apps/web/dist/ws.js "String(o.abbr || '').toLowerCase() === lo)" "String(o.abbr || '') === a)"
# CB4 a built-in click does not send (red on cmd_builtin_not_sent)
k apps/web/dist/ws.js 'try { await sendSeat(S.mode, QUICK[it.b][1]);' 'try { await 0;'
# CB5 the green 「✓ 已送出」 never goes (red on cmd_sent_never_fades)
k apps/web/dist/ws.js 'if (!c || c.seat !== S.mode || Date.now() - c.at >= CMD_SENT_MS) return' 'if (!c || c.seat !== S.mode) return'
# CB6 a built-in is sent to a seat that is not running (red on cmd_builtin_sent_to_stopped)
k apps/web/dist/ws.js "if (!running(S.mode) || carryLock(s)) { say(" "if (false) { say("
# CB7 a favourite is sent instead of put in the input (red on cmd_fav_put_sent, the 收藏-section check, before cmd_fav_sent_not_put)
k apps/web/dist/ws.js "    if (it.k !== 'f') {" "    if (true) {"
# CB8 on an AIB without fav_pin_order the short name goes to fav_edit anyway (red on cmd_saves_without_act)
k apps/web/dist/ws.js "    if (!cmdSaves()) { say('這版 AIB 還不會保存縮寫" "    if (false) { say('這版 AIB 還不會保存縮寫"
# CB9 aibd refuses (abbr_taken) but the page keeps the new name (red on cmd_refused_kept)
k apps/web/dist/ws.js '      Object.assign(f, was); const c = e' '      const c = e'
# CB10 a 25th pin is allowed (red on cmd_pin_over_24)
k apps/web/dist/ws.js '.filter((x) => x.pinned).length >= CMD_PIN_MAX)' '.filter((x) => x.pinned).length >= 1e9)'
# CB11 moving does not tell aibd (red on cmd_pin_order_body)
k apps/web/dist/ws.js "act('fav_pin_order', { order: P.map((x) => x.id) })" "Promise.resolve({ order: P.map((x) => x.id) })"
# CB12 hovering shows everything, the strip runs off the window (red on cmd_strip_first5)
k apps/web/dist/ws.js 'const show = S.cmdAll ? L : L.slice(0, CMD_SHOW),' 'const show = L,'
# CB13 after one ← → the redraw drops the focus and the next key goes nowhere (red on cmd_arrow_focus_lost)
k apps/web/dist/ws.js "render(); const b = document.querySelector('[data-tabpop=\"cmd\"]'); if (b && document.activeElement !== b) b.focus(); }" "render(); }"
# CB14 ⌥1 read from e.key, which a Mac turns into 「¡」 (red on cmd_alt_digit_by_key)
k apps/web/dist/ws.js "/^Digit[1-5]\$/.test(e.code || '')" "/^[1-5]\$/.test(e.key || '')"
# CB15 ⌥1 typed in the input (a ¡ on a Mac) is taken and sends 「回報進度」 mid-sentence (afb95 #988 N1; red on cmd_alt_digit_in_textbox)
k apps/web/dist/ws.js "&& !cmdTyping(e.target) && S.mode !== 'shared'" "&& S.mode !== 'shared'"
# CB16 after pinning the page keeps its own guess of the place, never asking aibd (9ad07 #988 L1; red on cmd_pin_order_not_resynced)
k apps/web/dist/ws.js 'else if (body.pinned !== undefined) cmdPinSync(); render(); })' 'render(); })'
# CB17 a C1 control character (U+0085) passes as a short name and aibd refuses it (9ad07 #988 L2; red on cmd_abbr_newline_kept)
k apps/web/dist/ws.js '\u007f-\u009f]/.test(a)) return' '\u007f]/.test(a)) return'
