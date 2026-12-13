#!/usr/bin/env bash
# aib-knives: os=any
# MB1-MB24: every seat's window has the change-model button; only a Claude seat is told it keeps its conversation; a
# choice is not sent until it is confirmed; a refusal says whether the model changed. All turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# MB1 the header has no button (red on msw_not_in_the_seat_header)
k apps/web/dist/ws.js '</span>${mswBtn(s)}<small>' '</span><small>'
# MB2 shown though aibd has no such act (red on msw_button_without_act)
k apps/web/dist/ws.js "!isLegacy(s) && hasAct('seat_model_set') === true;" "!isLegacy(s);"
# MB3a an archived seat has it (red on msw_button_on_archived)
k apps/web/dist/ws.js "const mswCan = (s) => !!s && !isArch(s) && " "const mswCan = (s) => !!s && "
# MB3b an old-style seat has it (red on msw_button_on_legacy)
k apps/web/dist/ws.js "!isArch(s) && !isLegacy(s) && hasAct('seat_model_set')" "!isArch(s) && hasAct('seat_model_set')"
# MB4 open in the header and on the card at once (red on msw_open_in_two_places)
k apps/web/dist/ws.js "S.mswap.seat === id && S.mswap.at === at ? S.mswap" "S.mswap.seat === id ? S.mswap"
# MB5 the row follows to another seat (red on msw_row_on_another_seat)
k apps/web/dist/ws.js "S.mswap && S.mswap.seat === id && S.mswap.at" "S.mswap && S.mswap.at"
# MB6 a busy seat drops the choice (red on msw_busy_drops_the_choice)
k apps/web/dist/ws.js "const MSW_NOT = ['seat_busy', " "const MSW_NOT = ["
# MB7a-MB7e a brand that starts anew is told it keeps its conversation (red on msw_memory_words, that brand)
k apps/web/dist/ws.js "!!s && pvKey(s.provider) === 'claude';" "!!s && ['claude', 'codex'].includes(pvKey(s.provider));"
k apps/web/dist/ws.js "!!s && pvKey(s.provider) === 'claude';" "!!s && ['claude', 'grok'].includes(pvKey(s.provider));"
k apps/web/dist/ws.js "!!s && pvKey(s.provider) === 'claude';" "!!s && ['claude', 'copilot'].includes(pvKey(s.provider));"
k apps/web/dist/ws.js "!!s && pvKey(s.provider) === 'claude';" "!!s && ['claude', 'agy'].includes(pvKey(s.provider));"
k apps/web/dist/ws.js "!!s && pvKey(s.provider) === 'claude';" "!!s && ['claude', ''].includes(pvKey(s.provider));"
# MB8 changed but not started again is put down as not sure (red on msw_halted_said_unchanged)
k apps/web/dist/ws.js "if (c === 'restart_refused') return { keep: false" "if (c === 'restart_refused_') return { keep: false"
# MB9 keys are taken while composing (red on msw_esc_while_composing; Enter has a check of its own on its line too)
k apps/web/dist/ws.js "!t.closest('.mswrow') || imeBusy(e)) return false;" "!t.closest('.mswrow')) return false;"
# MB10 a choice is sent at once (red on msw_sent_on_pick)
k apps/web/dist/ws.js "M.sel = String(v || ''); M.msg = ''; }" "M.sel = String(v || ''); M.msg = ''; mswGo(); }"
# MB11 another brand's models (red on msw_list_of_another_brand)
k apps/web/dist/ws.js "providers().find((x) => x.key === k) : null; return (p && p.models)" "providers().find((x) => x.key !== k) : null; return (p && p.models)"
# MB12 the text box is there with a list (red on msw_input_shown_with_a_list)
k apps/web/dist/ws.js "!L.length || M.sel === '*' ? mswInput(M)" "true ? mswInput(M)"
# MB13 no list and no text box (red on msw_no_list_no_input)
k apps/web/dist/ws.js "!L.length || M.sel === '*' ? mswInput(M)" "M.sel === '*' ? mswInput(M)"
# MB14a sent with nothing chosen (red on msw_sent_without_a_choice)
k apps/web/dist/ws.js "const no = !v ? mswW('need') : !MODEL_RE" "const no = v && !MODEL_RE"
# MB14b the model it has is sent again (red on msw_same_model_sent)
k apps/web/dist/ws.js ": v === was ? mswW('same') : '';" ": '';"
# MB15 two presses, two requests (red on msw_sent_twice)
k apps/web/dist/ws.js "S.dd = null; M.busy = true; M.msg" "S.dd = null; M.msg"
# MB16 the box is filled in for you (red on msw_prefilled)
k apps/web/dist/ws.js "o && o.seat === id ? mswVal(o) : ''" "o && o.seat === id ? mswVal(o) : 'sonnet'"
# MB17 what it was is not said (red on msw_was_not_said)
k apps/web/dist/ws.js "換成 {b}(原本是 {a}),接著" "換成 {b},接著"
# MB18 work in the background is not spoken of (red on msw_background_not_said)
k apps/web/dist/ws.js "再接回同一段對話。它在背景跑的工作也會停。" "再接回同一段對話。"
# MB19 a seat that is not running is told what a running one is (red on msw_background_not_said, not running)
k apps/web/dist/ws.js "(mswRuns(s) ? 'Run' : 'Idle')" "'Run'"
# MB20 a lost answer is put down as not changed (red on msw_unsure_not_said)
k apps/web/dist/ws.js "if (MSW_NOT.includes(c) || " "if (!c || MSW_NOT.includes(c) || "
# MB21 what was typed is gone when the page is drawn again (red on msw_typed_lost_on_redraw)
k apps/web/dist/ws.js 'value="${esc(M.v || '"''"')}" placeholder="${esc(mswW(' 'value="" placeholder="${esc(mswW('
# MB22 what was typed is gone when it moves to the card (red on msw_typed_lost_on_move)
k apps/web/dist/ws.js "o && o.seat === id ? mswVal(o) : ''" "''"
# MB23 a seat with no model of its own is given one (red on msw_now_guessed)
k apps/web/dist/ws.js "cur = String(s.model || '');" "cur = String(s.model || 'sonnet');"
# MB24 a code the page does not know is put down as not changed (red on msw_unsure_not_said zz_new)
k apps/web/dist/ws.js "if (MSW_NOT.includes(c) || " "if (c === 'zz_new' || MSW_NOT.includes(c) || "
# MB25 a refusal that may come after the model is written is put down as not changed (red on msw_unsure_not_said seat_archived)
k apps/web/dist/ws.js "const MSW_NOT = ['seat_busy', " "const MSW_NOT = ['seat_archived', 'seat_busy', "
# MB26 every reader gets the refusal in Chinese (red on msw_refusal_in_chinese)
k apps/web/dist/ws.js "call(W, c) ? mswW(W[c]) : ''" "call(W, c) ? MODEL_ERR[c] : ''"
# MB27 an owner check that was never asked is put down as not sure (red on msw_not_asked_said_unsure)
k apps/web/dist/ws.js "const c = !c0 || ((c0 === 'forbidden' || c0 === 'not_implemented') && why) ? why : c0;" "const c = c0 || why;"
# MB28 typed words go when the list is read late (red on msw_typed_lost_when_the_list_comes)
k apps/web/dist/ws.js "S.mswap.v = v; S.mswap.sel = '*'; };" "S.mswap.v = v; };"
