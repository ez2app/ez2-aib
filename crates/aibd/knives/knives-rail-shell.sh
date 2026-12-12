#!/usr/bin/env bash
# aib-knives: os=any
# The glass sidebar and the idle ball (rail.js, rail.css, the RAIL part of ws.js):
# RL1-RL8 the sidebar's own side (idle, ball with no timer, busy page kept, errors give the page back),
# RL9-RL17 the main page's side (nothing painted while shrunk, painted once on restore, pairing never hidden,
# slower reads only when chosen), RL18 the home page loads it, RL19-RL20 the settings are read from aibd. All turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# RL1 the ball keeps a timer running (red on rail_orb_has_timer)
k apps/web/dist/rail.js "if (dead || !P.idle || state === 'orb') return;" "if (dead || !P.idle) return;"
# RL2 activity does not start the wait again (red on rail_activity_ignored)
k apps/web/dist/rail.js "if (Date.now() - seenAt < P.idle * 60000 - 50) return arm();" ""
# RL3 the sidebar shrinks a busy page (red on rail_held_ignored)
k apps/web/dist/rail.js "(!cssOk || H.held(!!byHand))" "(!cssOk)"
# RL4 the page is hidden though the sidebar's style never came (red on rail_no_css_hides_page)
k apps/web/dist/rail.js "(!cssOk || H.held(!!byHand))" "(H.held(!!byHand))"
# RL5 the breathing goes on when the page is calm (red on rail_draws_when_calm)
k apps/web/dist/rail.js " && !host.classList.contains('calm') && !still();" " && !still();"
# RL6 the breathing ignores reduced motion (red on rail_reduced_motion_ignored)
k apps/web/dist/rail.js " && !host.classList.contains('calm') && !still();" " && !host.classList.contains('calm');"
# RL7 one number changes and the others are painted again (red on rail_paints_more_than_changed)
k apps/web/dist/rail.js "const put = (e, t) => { if (e && e.textContent !== t) {" "const put = (e, t) => { if (e) {"
# RL8 an error in the sidebar leaves the page hidden (red on rail_error_hides_page)
k apps/web/dist/rail.js "try { if (H) H.onState('full'); }" "try { if (H) H.held(true); }"
# RL9 the main page is painted while shrunk (red on rail_standby_paints)
k apps/web/dist/ws.js "    RL.dirty = true; railFeed(); return RL.on;" "    RL.dirty = true; railFeed(); return false;"
# RL10 render does not ask (red on rail_render_not_wired)
k apps/web/dist/ws.js "    if (railHold()) return; //" "    //"
# RL11 the page is not painted on restore (red on rail_restore_not_painted)
k apps/web/dist/ws.js "    if (was) { RL.dirty = false; render(); tick();" "    if (was) { RL.dirty = false; tick();"
# RL12 the pairing screen stays hidden (red on rail_hides_pairing)
k apps/web/dist/ws.js "    if (S.pair) { r.go('full'); return true; }" ""
# RL13 the page stays hidden after the sidebar is gone (red on rail_gone_page_hidden)
k apps/web/dist/ws.js "const r = railApi(); if (!r) { railState('full'); return true; }" "const r = railApi(); if (!r) { return true; }"
# RL14 a page with a letter half written shrinks by itself (red on rail_takes_draft)
k apps/web/dist/ws.js " || (i && i.value.trim()));" ");"
# RL15 an open dialog is hidden (red on rail_takes_dialog)
k apps/web/dist/ws.js " || S.sending || document.querySelector('dialog[open],#gtour')) return true;" " || S.sending) return true;"
# RL16 reads are slowed though the person is looking at the page (red on rail_slow_on_full)
k apps/web/dist/ws.js "function railSlow(k) { if (!RL.on) return false;" "function railSlow(k) {"
# RL17 one language misses a word (red on rail_words)
k apps/web/dist/rail.js "full: '全画面に戻す', " ""
# RL18 the sidebar is not loaded by the home page (red on rail_not_loaded)
k apps/web/dist/index.html '<script src="rail.js" defer></script>' ''
# RL19 the settings aibd keeps are never read (red on rail_settings_not_wired)
k apps/web/dist/ws.js "      if (typeof railLoad === 'function') railLoad();" ""
# RL20 a setting that was not kept is not told (red on rail_save_failed_silent)
k apps/web/dist/ws.js ".catch((e) => { say(errText(e), 'err'); railLoad(true); });" ".catch(() => {});"
