#!/usr/bin/env bash
# aib-knives: os=unix
# RP1–RP6 (18992 12-09; Andy 01:55 pressed Claude's 「重綁」 and the fingerprint window said 「重新登入 codex」:
# the usage panel redraws each minute, so between press and release another provider's button can move under
# the pointer): the page remembers which 重綁 was pressed and sends nothing when the release lands on another.
# Each, broken, turns the page test red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
pg() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# RP1 a release on another button still sends (reason: pressed_a_sent_b)
pg "    return !!down && down === attr + '=' + b.getAttribute(attr);" "    return !!down || down === attr + '=' + b.getAttribute(attr);"
# RP2 the card's 重綁 does not ask (reason: press_lock_not_on_relogin)
pg "    const rlb = x.closest('[data-relogin]'); if (rlb && !pressSame(e, rlb, 'data-relogin')) return;" "    const rlb = x.closest('[data-relogin]'); if (rlb && false && !pressSame(e, rlb, 'data-relogin')) return;"
# RP3 the relay row's 重綁 does not ask (reason: press_lock_not_on_relay)
pg "    { const b = x.closest('[data-arrelog]'); if (b && !pressSame(e, b, 'data-arrelog')) return;" "    { const b = x.closest('[data-arrelog]'); if (b && false && !pressSame(e, b, 'data-arrelog')) return;"
# RP4 the press is not recorded (reason: press_down_not_recorded)
pg "  el.addEventListener('pointerdown', (e) => { S.pressDown = (e.pointerType === 'mouse' && e.button !== 0) ? '' : pressKeyOf(e.target); }, true);" "  el.addEventListener('pointerdown', (e) => { S.pressDown = (e.pointerType === 'mouse' && e.button !== 0) ? '' : pressKeyOf(e.target); }, false);"
# RP5 the keyboard can no longer press 重綁 (reason: press_key_refused)
pg "    if (e && e.detail === 0) return true;" "    if (e && e.detail === 0) return false;"
# RP6 a press is kept for the next release (reason: press_down_kept)
pg "    const down = S.pressDown; S.pressDown = '';" "    const down = S.pressDown; S.pressDown = down;"
# RP7–RP10 (Andy 12-09: Codex's 重綁 broke the page): the device-code login card is drawn on its own row,
# never in the header's button slot (list and grid)
# RP7 the device card goes back into the header (reason: device_card_in_header)
pg "      const rlBig = !!(RELOG_NAME[k] && S.relog && S.relog.provider === k && !S.relog.done && S.relog.url && S.relog.mode === 'device');" "      const rlBig = !!(RELOG_NAME[k] && S.relog && S.relog.provider === k && !S.relog.done && S.relog.url && S.relog.mode === 'devise');"
# RP8 another provider's card moves too (reason: login_card_on_other_provider)
pg "      const rlBig = !!(RELOG_NAME[k] && S.relog && S.relog.provider === k && !S.relog.done && S.relog.url && S.relog.mode === 'device');" "      const rlBig = !!(RELOG_NAME[k] && S.relog && (S.relog.provider === k || true) && !S.relog.done && S.relog.url && S.relog.mode === 'device');"
# RP9 the list view drops the card row (reason: login_card_row_not_in_list)
pg '${relay ? '"''"' : pick + `<span class="acbtn">${btn}</span>`}</div>${rlRow}${note}' '${relay ? '"''"' : pick + `<span class="acbtn">${btn}</span>`}</div>${note}'
# RP10 the grid view drops the card row (reason: login_card_row_not_in_grid)
pg '<span class="acbtn">${btn}</span></div>`}${rlRow}</div>`;' '<span class="acbtn">${btn}</span></div>`}</div>`;'
echo "knives-relogin-press: 全咬"
