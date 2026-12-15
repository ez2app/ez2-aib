#!/usr/bin/env bash
# aib-knives: os=any
# PH1–PH15: a redraw replaces every button, so one that came between press and release swallowed the press (send, stop and event
# cards: 8 to 10 of 60). While something is pressed the page waits, at most 1.5 s; it never presses by itself, never stays stopped,
# and a press that outlived a redraw does not land on another seat or another action.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PH1 the page does not wait (red on press_not_wired)
k apps/web/dist/ws.js "    if (pressHold()) return;" "    if (false) return;"
# PH2 a release that never comes stops the page (red on press_holds_forever)
k apps/web/dist/ws.js "if (Date.now() - PRESS.at > PRESS.max) { PRESS.drew = true; return false; }" ""
# PH3 nothing redraws when the time is up (red on press_holds_forever)
k apps/web/dist/ws.js "t: setTimeout(flush, PRESS.max + 10) });" "t: 0 });"
# PH4 the redraw that was owed is dropped (red on press_no_redraw_after)
k apps/web/dist/ws.js "PRESS.at = 0; flush(); };" "PRESS.at = 0; };"
# PH5 a cancelled touch leaves the page waiting (red on press_stuck_after pointercancel)
k apps/web/dist/ws.js "for (const t of ['pointercancel', 'dragstart'," "for (const t of ['dragstart',"
# PH6 a window that lost focus leaves the page waiting (red on press_stuck_after blur)
k apps/web/dist/ws.js "win.addEventListener('blur', end);" "win.addEventListener('blur', () => {});"
# PH7 a touch is redrawn before its click arrives (red on press_touch_redrawn_before_click)
k apps/web/dist/ws.js "if (e.pointerType === 'mouse') return end();" "return end();"
# PH8 the right button counts as a press (red on press_right_button)
k apps/web/dist/ws.js "if (e.button === 0) begin(e.target);" "begin(e.target);"
# PH9 a long press lands on another seat's button (red on press_hits_another_seat)
k apps/web/dist/ws.js "(PRESS.drew && k !== pressOf(e.target))" "false"
# PH10 send goes to the seat that came on screen meanwhile (red on press_sends_to_another_seat)
k apps/web/dist/ws.js "(PRESS.mode !== S.mode || (PRESS.drew" "(false || (PRESS.drew"
# PH11 releasing elsewhere is judged although nothing was redrawn (red on press_compares_without_redraw)
k apps/web/dist/ws.js "(PRESS.drew && k !== pressOf(e.target))" "(k !== pressOf(e.target))"
# PH12 a click made by the keyboard or by code is refused (red on press_blocks_code_clicks)
k apps/web/dist/ws.js "      if (!e.detail) return; //" "      //"
# PH13 a held space bar stops the page (red on press_space_repeat_holds_forever)
k apps/web/dist/ws.js "if (e.key === ' ' && !e.repeat && e.target" "if (e.key === ' ' && e.target"
# PH14 the next click is refused too (red on press_blocks_the_next_click)
k apps/web/dist/ws.js "PRESS.key = ''; end();" "end();"
# PH15 the timer of an earlier stop takes back the new one (red on stop_disarmed_by_old_timer)
k apps/web/dist/ws.js "clearTimeout(S.stopT); S.stopT = setTimeout(" "setTimeout("
