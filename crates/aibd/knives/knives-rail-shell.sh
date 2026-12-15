#!/usr/bin/env bash
# aib-knives: os=any
# The glass sidebar and the idle ball (rail.js, rail.css, the RAIL part of ws.js):
# RL1-RL8 the sidebar's own side (idle, ball with no timer, busy page kept, errors give the page back),
# RL9-RL17 the main page's side (nothing painted while shrunk, painted once on restore, pairing never hidden,
# slower reads only when chosen), RL18 the home page loads it, RL19-RL20 the settings are read from aibd. All turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red. RL21-RL30: the settings are waited
# for, confirmations and the countdown are never covered, no unseen sending, a lost AIB shows on the ball.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# RL1 the ball keeps a timer running (red on rail_orb_has_timer)
k apps/web/dist/rail.js "if (dead || !ready || !P.idle || state === 'orb') return;" "if (dead || !ready || !P.idle) return;"
# RL2 activity does not start the wait again (red on rail_activity_ignored)
k apps/web/dist/rail.js "if (Date.now() - last() < P.idle * 60000 - 50) return arm();" ""
# RL3 the sidebar shrinks a busy page (red on rail_held_ignored)
k apps/web/dist/rail.js "(!cssOk || H.held(!!byHand))" "(!cssOk)"
# RL4 the page is hidden though the sidebar's style never came (red on rail_no_css_hides_page)
k apps/web/dist/rail.js "(!cssOk || H.held(!!byHand))" "(H.held(!!byHand))"
# RL5 the breathing goes on when the page is calm (red on rail_draws_when_calm)
k apps/web/dist/rail.js " && !host.classList.contains('calm') && !still();" " && !still();"
# RL6 the breathing ignores reduced motion (red on rail_reduced_motion_ignored)
k apps/web/dist/rail.js " && !host.classList.contains('calm') && !still();" " && !host.classList.contains('calm');"
# RL7 one number changes and the others are painted again (red on rail_me_repaints, which comes first; rail_paints_more_than_changed sees it too)
k apps/web/dist/rail.js "const put = (e, t) => { if (e && e.textContent !== t) {" "const put = (e, t) => { if (e) {"
# RL8 an error in the sidebar leaves the page hidden (red on rail_error_hides_page)
k apps/web/dist/rail.js "try { if (H) H.onState('full'); }" "try { if (H) H.held(true); }"
# RL9 the main page is painted while shrunk (red on rail_standby_paints)
k apps/web/dist/ws.js "    RL.dirty = true; railFeed(); return RL.on;" "    RL.dirty = true; railFeed(); return false;"
# RL10 render does not ask (red on rail_render_not_wired)
k apps/web/dist/ws.js "    if (railHold()) return; //" "    //"
# RL11 the page is not painted on restore (red on rail_restore_not_painted)
k apps/web/dist/ws.js "b.style.top = b.style.bottom = ''; render(); tick();" "b.style.top = b.style.bottom = ''; tick();"
# RL12 the pairing screen stays hidden (red on rail_hides_pairing)
k apps/web/dist/ws.js "    if (S.pair) { r.go('full'); return true; }" ""
# RL13 the page stays hidden after the sidebar is gone (red on rail_gone_page_hidden)
k apps/web/dist/ws.js "const r = railApi(); if (!r) { railState('full'); return true; }" "const r = railApi(); if (!r) { return true; }"
# RL14 a page with a letter half written shrinks by itself (red on rail_takes_draft)
k apps/web/dist/ws.js " || (i && i.value.trim()));" ");"
# RL15 an open dialog is hidden (red on rail_takes_dialog)
k apps/web/dist/ws.js " || S.sending || document.querySelector(RL_KEEP)) return true;" " || S.sending) return true;"
# RL16 reads are slowed though the person is looking at the page (red on rail_slow_on_full)
k apps/web/dist/ws.js "if (!RL.on || (PUSH.up === true && !S.live)) return false;" "if (PUSH.up === true && !S.live) return false;"
# RL17 one language misses a word (red on rail_words)
k apps/web/dist/rail.js "full: '全画面に戻す', " ""
# RL18 the sidebar is not loaded by the home page (red on rail_not_loaded)
k apps/web/dist/index.html '<script src="rail.js" defer></script>' ''
# RL19 the settings wait for an event that may never come (red on rail_settings_need_event)
k apps/web/dist/ws.js "if (typeof railLoad === 'function') queueMicrotask(railLoad); " ""
# RL20 a setting that was not kept is not told in the sidebar (red on rail_save_failed_silent)
k apps/web/dist/ws.js " if (r) r.note(t); railLoad(true); });" " railLoad(true); });"
# RL21 the page shrinks before the settings are read: "never" is shrunk too (red on rail_shrinks_before_settings)
k apps/web/dist/rail.js "if (dead || !ready || !P.idle || state === 'orb') return;" "if (dead || !P.idle || state === 'orb') return;"
# RL22 the page shrinks over an open "end AIB" warning or a question in the page (red on rail_hides_confirm)
k apps/web/dist/ws.js "'dialog[open],#gtour,[role=\"alertdialog\"]," "'dialog[open],#gtour,"
# RL23 the countdown and its cancel button are under the sidebar (red on rail_hides_countdown)
k apps/web/dist/ws.css "html.railstby .nst{z-index:901}" "html.railstby .nst{z-index:899}"
# RL24 the countdown sits on the ball (red on rail_hides_countdown)
k apps/web/dist/ws.js "const [x, y] = spots.find(free) || spots[0];" "const [x, y] = spots[0];"
# RL25 a ready-made line goes to a seat nobody can see (red on rail_key_sends_unseen)
k apps/web/dist/ws.js "    if (RL.on) return; // 收著時看不到是哪一席" "    // 收著時看不到是哪一席"
# RL26 AIB cannot be reached and the ball looks fine (red on rail_lost_not_shown)
k apps/web/dist/rail.js "off: !!(x && x.off), news" "off: false, news"
# RL27 the page does not say AIB cannot be reached (red on rail_lost_not_fed)
k apps/web/dist/ws.js "const railOff = () => /^(連不上|讀取出錯|沒有權限)/.test(S.banner || '');" "const railOff = () => false;"
# RL28 the user's style can hide the ball while the page is hidden (red on rail_host_style)
k apps/web/dist/rail.js "host.style.setProperty(k, v, 'important');" "host.style.setProperty(k, v);"
# RL29 the second click of a double click lands on the page (red on rail_second_click)
k apps/web/dist/ws.js "if (e.detail && Date.now() < RL.eat) {" "if (false) {"
# RL30 slowed reads go on when the stream is cut, so a lost AIB is seen minutes late (red on rail_slow_hides_lost)
k apps/web/dist/ws.js "if (!RL.on || (PUSH.up === true && !S.live)) return false;" "if (!RL.on) return false;"
# RL31 the page shrinks while the AI being watched is still running (red on rail_shrinks_while_ai_runs)
k apps/web/dist/rail.js "Number(H.worked && H.worked()) || 0" "0"
# RL32 the wait does not start again when the AI ends (red on rail_run_end_not_stamped)
k apps/web/dist/ws.js "else if (RL.wk) RL.workAt = now;" ""
# RL33 an AI that spoke and then hung keeps the page open for good (red on rail_stuck_keeps_open)
k apps/web/dist/ws.js "Math.min(now, t + RL_QUIET)" "now"
# RL34 the page shrinks over a half-filled GitHub token form (red on rail_hides_confirm)
k apps/web/dist/ws.js "'fvconf', 'ghtok', 'hoclear'," "'fvconf', 'hoclear',"
# RL35 an AI nobody is looking at keeps the page open (red on rail_other_seat_counts)
k apps/web/dist/ws.js "const id = S.mode, se = lastSession(id);" "const id = (present()[0] || {}).seat_id, se = lastSession(id);"
# RL36 a page whose first read of the settings failed never reads them again (red on rail_settings_no_retry)
k apps/web/dist/ws.js " RL.again = setTimeout(railLoad, 60000);" ""
# RL37 Enter that only picks a word in the input method sends (red on rail_ask_ime_sends)
k apps/web/dist/rail.js "if (e.key !== 'Enter' || e.keyCode === 229 || e.shiftKey" "if (e.key !== 'Enter' || e.shiftKey"
# RL38 a second Enter while it is sending sends it twice (red on rail_ask_key_not_passed: the second one goes out without its key)
k apps/web/dist/rail.js "if (!v || A.busy) return;" "if (!v) return;"
# RL39 a line that was not sent is thrown away (red on rail_ask_fail_silent)
k apps/web/dist/rail.js "if (!A.err) ta.value = '';" "ta.value = '';"
# RL40 the box does not say who gets it (red on rail_ask_no_name)
k apps/web/dist/rail.js "put(\$('.askto'), to);" "put(\$('.askto'), '');"
# RL41 attachments or a reply left on the hidden page go along unseen (red on rail_ask_sends_unseen)
k apps/web/dist/ws.js "if (CT.att.length || CT.txt.length || (CT.fil || []).length || (S.cinbAns && S.cinbAns.seat === id)) return { to: '', no: 'askMore', key };" ""
# RL42 the sidebar shrinks over a half-typed line (red on rail_ask_shrinks_while_typing)
k apps/web/dist/rail.js "if (\$('.askbox textarea').value.trim()) { seenAt = Date.now(); return arm(); }" ""
# RL43 a tool this machine does not have is drawn (red on rail_tool_dead_button)
k apps/web/dist/rail.js "no = !D.tools.includes(k);" "no = false;"
# RL44 the box waits for the page's slow re-read before it says sent (red on rail_ask_hangs)
k apps/web/dist/ws.js "if (RL.sent && !S.sending) RL.sent();" ""
# RL45 Alt+Up / Down does not keep the new order (red on rail_sort_keys)
k apps/web/dist/rail.js "L.splice(Math.max(0, i + d), 0, k); pinsTo(L);" "L.splice(Math.max(0, i + d), 0, k);"
# RL46 a pointer that only passes over the ball opens the sidebar (red on rail_hover_opens_early)
k apps/web/dist/rail.js "for (const t of ['pointerleave', 'pointerdown']) o.addEventListener(t, off);" "for (const t of ['pointerleave', 'pointerdown']) o.addEventListener(t, () => {});"
# RL47 the settings open below the fold, half a row showing (red on rail_settings_cut_off)
k apps/web/dist/rail.js "if (!was) { setSee(); shapeIt(); } }" "}"
# RL48 the page moved to another seat while it was put away: the box names one, the line goes to the other (red on rail_ask_wrong_seat)
k apps/web/dist/ws.js "if (moved) return { to: '', no: 'askMoved', key };" ""
# RL49 the half-typed line follows the page to the other seat's draft (red on rail_ask_draft_moves)
k apps/web/dist/ws.js "at: k === 'shared' ? 'shared' : id," "at: k === 'shared' ? 'shared' : S.mode,"
# RL50 what the box showed is not compared when it is sent (red on rail_ask_old_box_sends)
k apps/web/dist/ws.js "if (key !== now) return { ok: false, key: 'askMoved' };" ""
# RL51 the send does not look again at who it goes to (red on rail_ask_sends_after_switch)
k apps/web/dist/rail.js "if (H.draft) H.draft(ta.value, true); if (askOff()) return;" "if (askOff()) return; if (H.draft) H.draft(ta.value, true);"
# RL52 a pairing kept from before the update sends where the page would not (red on rail_ask_carried_sends)
k apps/web/dist/ws.js "if (k === 'shared' ? carryBlocked('shared').length : k === 'seat' && carryLock(s))" "if (false)"
# RL53 the shared chat does not say who it goes to (red on rail_ask_shared_who)
k apps/web/dist/ws.js "(r ? r.word('shared') : '') + railWho()" "(r ? r.word('shared') : '')"
# RL54 one Enter sends a half-written line (red on rail_ask_one_enter_sends)
k apps/web/dist/rail.js "if (!(now - A.at <= 500 &&" "if (!(A.at >= 0 &&"
# RL55 a failure with no reason says nothing (red on rail_ask_fail_no_words)
k apps/web/dist/rail.js "String((r && r.msg) || w('askFail'))" "String((r && r.msg) || '')"
# RL56 letting go outside the window leaves the sidebar stuck to the pointer (red on rail_drag_sticks)
k apps/web/dist/rail.js "if (e.buttons === 0) return stop(); " ""
# RL57 a file dropped beside the sidebar replaces the whole page (red on rail_file_opens)
k apps/web/dist/rail.js "e.preventDefault(); e.stopPropagation(); e.dataTransfer.dropEffect" "e.stopPropagation(); e.dataTransfer.dropEffect"
# RL58 a long name is cut where the seat code is (red on rail_ask_name_cut)
k apps/web/dist/rail.css "overflow:hidden auto;scrollbar-width:thin;overflow-wrap:anywhere}" "overflow:hidden;text-overflow:ellipsis;white-space:nowrap}"
# RL59 the ball that appears under a pointer nobody moves opens by itself (red on rail_orb_opens_itself)
k apps/web/dist/rail.js "if (hv || !hp || e.buttons || (e.clientX === hp[0] && e.clientY === hp[1])) return;" "if (hv || !hp || e.buttons) return;"
# RL60 a busy AI's line waits its turn and the box says only "sent" (red on rail_ask_busy_not_said)
k apps/web/dist/rail.js "w(r.queued ? 'askWait' : 'askOk', to)" "w('askOk', to)"
