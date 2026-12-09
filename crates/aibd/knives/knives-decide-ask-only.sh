#!/usr/bin/env bash
# aib-knives: os=any
# DA1–DA11 (12-09 / 12-10): the 「等你決定」 card splits a seat's line into option buttons only when it is a question (ends in ?)
# or numbered (1. 2.); a status line cut by 「 / 」 is not a set of options. A card that just changed takes no option click
# for 1 s, and a line under the buttons says which seat the button's words go to. A seat window, which has the
# 「待決 N」 button, draws no decide cards above the input (the button floats them); other pages keep the stack.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DA1 a status line with 「 / 」 is split into buttons again (red on dq_status_line_split)
k apps/web/dist/ws.js "    if (!ask) return [];" "    if (!ask && false) return [];"
# DA2 a question no longer splits (red on dq_question_slash_lost)
k apps/web/dist/ws.js "    if (!ask) return [];" "    if (!ask || true) return [];"
# DA3 the 1 s wait after a card changes is gone (red on dq_pick_new_card_taken)
k apps/web/dist/ws.js "  const pickTooSoon = (el) => !!(el && el.dataset && el.dataset.pat && Date.now() - Number(el.dataset.pat) < PICK_WAIT);" "  const pickTooSoon = (el) => !!(el && el.dataset && el.dataset.pat && Date.now() - Number(el.dataset.pat) < 0);"
# DA4 the click no longer checks the wait (red on dq_click_not_guarded)
k apps/web/dist/ws.js "    if (pk) { if (pickTooSoon(pk)) return say('題目剛換過,看清楚再按一次'); return answer(" "    if (pk) { return answer("
# DA5 the seen time moves on every draw, so the wait never ends (red on dq_pick_seen_moves)
k apps/web/dist/ws.js "  function pickAt(k) { if (!PICK_SEEN.has(k)) {" "  function pickAt(k) { if (true) {"
# DA6 the line saying where the words go is gone (red on dq_box_not_wired)
k apps/web/dist/ws.js '<div class="dsend">按一個鈕 = 把鈕上的字送給 @${esc(seatName(s))}</div>' ''
# DA7 the seat window draws the cards above the input again (red on needs_drawn_in_seat_window)
k apps/web/dist/ws.js "    if (!L.length || tab || S.needsFold || S.tabPop === 'need') return msg ?" "    if (!L.length || S.needsFold || S.tabPop === 'need') return msg ?"
# DA8 the seat window asks for the full stack (red on cinb_not_above_composer)
k apps/web/dist/ws.js '${cinbCtx(s)}${needsHtml(true)}' '${cinbCtx(s)}${needsHtml()}'
# DA9 the same card with a changed question keeps the old wait (red on dq_box_not_wired)
k apps/web/dist/ws.js " + ':' + pickKey(q, opts, c && c.rec)); // aeb5c L1" "); // aeb5c L1"
# DA10 the wait key is the question alone again, so options changed in place keep the old wait (red on dq_pick_key_question_only)
k apps/web/dist/ws.js "ntHash([String(q || ''), String(rec || '')].concat(opts || []).join('\\n'));" "ntHash(String(q || ''));"
# DA11 a full table is cleared whole, so every card waits again (red on dq_pick_seen_cleared_all)
k apps/web/dist/ws.js "if (PICK_SEEN.size >= 200) PICK_SEEN.delete(PICK_SEEN.keys().next().value);" "if (PICK_SEEN.size >= 200) PICK_SEEN.clear();"
