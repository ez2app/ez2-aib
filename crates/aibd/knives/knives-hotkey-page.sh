#!/usr/bin/env bash
# aib-knives: os=any
# GK1-GK16: the page's side of the keys that work in other programs (the GKEY part of ws.js): it acts only on aibd's
# yes, only shows things, never over a question or a wait for the person, says when it was used, and its settings row
# says what is wrong. All turn the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# GK1 it acts whatever aibd answers: an old key, another page's, a second time (red on gkey_acts_without_yes)
k apps/web/dist/ws.js "if (r && r.ok === true && !gkHeld()) gkDo(o.do);" "if (r && !gkHeld()) gkDo(o.do);"
# GK2 it acts over an open question (red on gkey_over_a_question)
k apps/web/dist/ws.js "|| typeof o.n !== 'string' || gkHeld()) return;" "|| typeof o.n !== 'string') return;"
# GK3 a question that opened while aibd was asked is not looked at (red on gkey_over_a_question late)
k apps/web/dist/ws.js "if (r && r.ok === true && !gkHeld())" "if (r && r.ok === true)"
# GK4 it acts while a fingerprint is waited for (red on gkey_over_a_question finger)
k apps/web/dist/ws.js "const gkHeld = () => railHeld(true) || actsLong(Date.now());" "const gkHeld = () => railHeld(true);"
# GK5 an act that came back still counts as waiting (red on gkey_waiting_for_ever)
k apps/web/dist/ws.js "ACTS.add(t); p.then(off, off); return p;" "ACTS.add(t); return p;"
# GK6 a word it does not know is asked for (red on gkey_unknown_taken)
k apps/web/dist/ws.js "if (!o || !GK_DO.includes(o.do) ||" "if (!o ||"
# GK7 the block is read as an event and makes the page read again (red on gkey_taken_as_event)
k apps/web/dist/ws.js "if (gkBlock(blk)) { gkHear(blk); continue; }" "if (gkBlock(blk)) gkHear(blk);"
# GK8 a page nobody touched says it was used (red on gkey_used_by_nobody)
k apps/web/dist/ws.js "if (!GK.page || !GK.at || !gkOn()) return;" "if (!GK.page || !gkOn()) return;"
# GK9 a page that connects again does not say when it was used (red on gkey_not_said_on_connect)
k apps/web/dist/ws.js "{ GK.page = o.page; gkUsed(); return; }" "{ GK.page = o.page; return; }"
# GK10 every movement is told (red on gkey_used_too_often)
k apps/web/dist/ws.js "if (now || GK.at - GK.said >= 10000) gkUsed();" "gkUsed();"
# GK11 coming back to this window waits for the ten seconds (red on gkey_back_not_said)
k apps/web/dist/ws.js "if (now || GK.at - GK.said >= 10000) gkUsed();" "if (GK.at - GK.said >= 10000) gkUsed();"
# GK12 the row is drawn where there are no such keys (red on gkey_settings_where_none)
k apps/web/dist/ws.js "|| !c.run || c.run.here !== true) return '';" "|| !c.run) return '';"
# GK13 a key another program has is shown as if it worked (red on gkey_not_given_unsaid)
k apps/web/dist/ws.js "g.on && c.run.keys && c.run.keys[GK_DO.indexOf(k)] === false;" "false;"
# GK14 the settings are read on every redraw (red on gkey_settings_polls)
k apps/web/dist/ws.js "{ GK.asked = true; GK.read = Date.now(); act(" "{ GK.read = Date.now(); act("
# GK15 Escape while waiting for new keys is called a wrong key (red on gkey_esc_not_cancel)
k apps/web/dist/ws.js "if (e.key === 'Escape') { render(); return true; }" ""
# GK16 a second press closes the box it just opened (red on gkey_second_ask_closes)
k apps/web/dist/rail.js "ask: safe(() => { if (\$('.askfly').hidden) askOpen(); else \$('.askbox textarea').focus(); })," "ask: safe(askOpen),"
# GK17 a computer that takes no screenshot shows its key all the same (red on gkey_dead_shot_shown)
k apps/web/dist/ws.js "\${gkDos().map(key).join('')}" "\${GK_DO.map(key).join('')}"
# GK18 and sends it (red on gkey_dead_shot_sent)
k apps/web/dist/ws.js "v[k] = L.includes(k) ? o[k] || '' : '';" "v[k] = o[k] || '';"
# GK19 the row stays as it was first read (red on gkey_old_state_shown)
k apps/web/dist/ws.js "(gkHas() && !gkSeen() && Date.now() - GK.read > 1000)" "false"
# GK20 a computer without such keys is asked at every redraw (red on gkey_settings_polls none_here)
k apps/web/dist/ws.js "(gkHas() && !gkSeen() &&" "(!gkSeen() &&"
# GK21 a click elsewhere leaves it waiting for a key (red on gkey_wait_eats_a_letter click)
k apps/web/dist/ws.js "return; GK.wait = ''; setTimeout(render, 300); }" "return; setTimeout(render, 300); }"
# GK22 a letter typed in a box is taken for the new key (red on gkey_wait_eats_a_letter box)
k apps/web/dist/ws.js "if (!gkSeen() || /^(INPUT|TEXTAREA|SELECT)\$/.test(((e.composedPath && e.composedPath()[0]) || e.target || {}).tagName || '')) {" "if (!gkSeen()) {"
# GK23 in the sidebar's own box the letter is still taken (red on gkey_wait_eats_a_letter sidebar)
k apps/web/dist/ws.js "(e.composedPath && e.composedPath()[0]) || e.target" "e.target"
# GK24 "asking the system" stays though it is done (red on gkey_starting_stays)
k apps/web/dist/ws.js "GK.tries++; setTimeout(gkBack, 1500);" "GK.tries++;"
