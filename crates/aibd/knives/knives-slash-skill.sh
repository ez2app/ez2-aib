#!/usr/bin/env bash
# aib-knives: os=any
# SL1–SL14 (12-09, r10): typing / at the start of the input (or after a space) in a seat window or the shared conversation
# shows the skill list from skill_list: filtered by name and description as you type, ↑↓ / Enter / Tab / Esc, the pick put in
# as 「/<name> 」 and never sent. A seat window lists what that seat's AI can use; the shared conversation follows the @ seats.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SL1 a / in the middle of a word (a path, a fraction) opens the list (red on slash_trigger_mid_word)
k apps/web/dist/ws.js "SL_RE = /(^|\\s)\\/([^\\s/]*)\$/;" "SL_RE = /()\\/([^\\s/]*)\$/;"
# SL2 skills that are off, or for another AI, are listed (red on slash_seat_filter)
k apps/web/dist/ws.js "return P ? P.some(on) : en.length > 0 || x.kind === 'linked'; };" "return true; };"
# SL3 the description is not searched (red on slash_filter_description)
k apps/web/dist/ws.js " || String(x.description || '').toLowerCase().includes(q), pre" ", pre"
# SL4 typing with nothing matching still shows an empty box (red on slash_no_match_shown)
k apps/web/dist/ws.js "return SL.q && SL.list && !SL.err ? SL_NONE :" "return false ? SL_NONE :"
# SL5 a description is put in as markup (red on slash_plain_text)
k apps/web/dist/ws.js "<small>\${esc(String(x.description || '').replace(/\\s+/g, ' ').slice(0, 160))}</small>" "<small>\${String(x.description || '').replace(/\\s+/g, ' ').slice(0, 160)}</small>"
# SL6 Enter while picking a character (注音 / IME) puts a skill in (red on slash_enter_taken_while_composing)
k apps/web/dist/ws.js "if ((e.key === 'Enter' || e.key === 'Tab') && !e.shiftKey && !imeBusy(e)) { slPut(" "if ((e.key === 'Enter' || e.key === 'Tab') && !e.shiftKey && !imeBusy({})) { slPut("
# SL7 with nothing to choose, Enter is eaten and the text is not sent (red on slash_enter_without_items)
k apps/web/dist/ws.js "    if (!L.length) return false;
    if (e.key === 'ArrowDown'" "    if (!L.length) return true;
    if (e.key === 'ArrowDown'"
# SL8 every key asks aibd for the list again (red on slash_load_paced)
k apps/web/dist/ws.js "if (SL.busy || (SL.at && Date.now() - SL.at < SL_TTL)) return" "if (SL.busy) return"
# SL9 an AIB without skill_list is asked anyway (red on slash_no_act_reason)
k apps/web/dist/ws.js "    if (hasAct('skill_list') !== true) { SL.state = 'no_act'; return Promise.resolve(); }" "    if (false) { SL.state = 'no_act'; return Promise.resolve(); }"
# SL10 the shared conversation ignores the @ seats and lists every skill (red on slash_shared_targets)
k apps/web/dist/ws.js "return T.length ? [...new Set(T.map((s) => String(s.provider || '').toLowerCase()))] : null;" "return null;"
# SL11 the pick is put in but the draft is not kept (red on slash_enter_inserts)
k apps/web/dist/ws.js "    i.dispatchEvent(new Event('input', { bubbles: true })); slPaint();" "    slPaint();"
# SL12 typing in the input never opens the list (red on slash_not_wired)
k apps/web/dist/ws.js "    slTyped(e.target); // r10" "    // r10"
# SL13 the list opens in an item's conversation too, which is not in scope (red on slash_outside_scope)
k apps/web/dist/ws.js "typeof seatById === 'function' && seatById(S.mode) ? 'seat' : '');" "'seat');"
# SL14 Esc does not close the list (red on slash_escape)
k apps/web/dist/ws.js "    if (e.key === 'Escape') { SL.open = false; slPaint(); return true; }" "    if (false) { SL.open = false; slPaint(); return true; }"
