#!/usr/bin/env bash
# aib-knives: os=any
# RP1–RP8 (18992 12-09; Andy 01:55 pressed Claude's 「重綁」 and the fingerprint window said 「重新登入 codex」:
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
pg "  function pressDownAt(e) { S.pressDown = (e && e.pointerType === 'mouse' && e.button !== 0) ? '' : pressKeyOf(e && e.target); }" "  function pressDownAt(e) { S.pressDown = (e && e.pointerType === 'mouse' && e.button !== 0) ? '' : pressKeyOf(e && e.target) && ''; }"
# RP5 the keyboard can no longer press 重綁 (reason: press_key_refused)
pg "    if (e && e.detail === 0) return true;" "    if (e && e.detail === 0) return false;"
# RP6 a press is kept for the next release (reason: press_down_kept)
pg "    const down = S.pressDown; S.pressDown = '';" "    const down = S.pressDown; S.pressDown = down;"
# RP7 the press is recorded under #app only: the event card dialog's 重綁 never sends (reason: press_down_not_on_document; aeb5c REVIEW-pr979 M1)
pg "  document.addEventListener('pointerdown', pressDownAt, true);" "  el.addEventListener('pointerdown', pressDownAt, true);"
# RP8 a right-button press is recorded (reason: press_right_button_recorded)
pg "  function pressDownAt(e) { S.pressDown = (e && e.pointerType === 'mouse' && e.button !== 0) ? '' : pressKeyOf(e && e.target); }" "  function pressDownAt(e) { S.pressDown = (e && e.pointerType === 'mouse' && e.button !== 0 && false) ? '' : pressKeyOf(e && e.target); }"
echo "knives-relogin-press: 全咬"
