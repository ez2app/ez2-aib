#!/usr/bin/env bash
# aib-knives: os=any
# SP1–SP36: the page of the AIs that manage a site. Nothing changed: it opens unasked; changed: both sides and a fingerprint; the host's no
# or no answer: no fingerprint. Any role can be bound. All turn the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SP1 the chat does not open once it started (red on bnd_same_asks)
k apps/web/dist/ws.js "if (seatById(seat)) { S.mode = seat; S.atOpen = false; } return render(); } catch (e) {" "return render(); } catch (e) {"
# SP2 what changed is not asked for (red on bnd_changed_not_shown)
k apps/web/dist/ws.js "if (c === 'site_bind_changed') try {" "if (c === 'site_bind_none') try {"
# SP3 only the new side is shown (red on bnd_changed_not_shown)
k apps/web/dist/ws.js "<small>\${esc(bndW('was'))}:\${esc(c.was)}</small>" ""
# SP4 the address the host gave is put in unescaped (red on bnd_changed_not_shown)
k apps/web/dist/ws.js "\${esc(bndW('now'))}:\${esc(c.now)}" "\${esc(bndW('now'))}:\${c.now}"
# SP5 confirmed again and not started (red on bnd_renew_not_started)
k apps/web/dist/ws.js "C.busy = false; return bndGo(seat); } catch (e) {" "C.busy = false; } catch (e) {"
# SP6 a tool is named by its code (red on r45_tool_words_one_table first, then bnd_tools_in_code; b58db 12-17 re-anchored: the words moved into TOOL_W; again for the raw-name groups, afb95 toolwords1 L2)
k apps/web/dist/ws.js "const r = toolPlain(t), v = toolVerb(String(t));" "const r = toolPlain(t), v = String(t);"
# SP7 a record that cannot be trusted says nothing (red on bnd_untrusted_not_said)
k apps/web/dist/ws.js "if (!rows.length) return \`<div class=\"bndc\">\${esc(bndOf('c', 'none'))}</div>\`;" "if (!rows.length) return '';"
# SP8 a fingerprint is offered where the host said no (red on bnd_finger_where_it_does_not_help)
k apps/web/dist/ws.js "const y = C.st !== 'changed' ? ['open', 'retry'] :" "const y = C.st !== 'changed' ? ['renew', 'again'] :"
# SP9 a role somebody made cannot be chosen (red on bnd_own_role_not_offered)
k apps/web/dist/ws.js "part('mine', L.filter(([u]) => !personaBuiltin(u)), bndW('noMine'))" "part('mine', [], bndW('noMine'))"
# SP10 bound with no role chosen (red on bnd_bind_without_role)
k apps/web/dist/ws.js "if (!F || F.seat || !F.pick || F.busy) return;" "if (!F || F.seat || F.busy) return;"
# SP11 the open names no card (red on bnd_open_body)
k apps/web/dist/ws.js "sites: [F.site], site_card: F.card, idem_key: F.key" "sites: [F.site], idem_key: F.key"
# SP12 a program that did not start is called started (red on bnd_not_started_said_started)
k apps/web/dist/ws.js "if (!bad) say(bndW('bound'));" "say(bndW('bound'));"
# SP13 unbound at the first press (red on bnd_end_not_asked)
k apps/web/dist/ws.js "    if (B.form && B.form.busy) return;" "    if (k === 'end') { B.form = { seat: v, end: true }; return bndDo('site_bind_end', {}, 'endOk'); } if (B.form && B.form.busy) return;"
# SP14 a program still there after unbinding is kept quiet (red on bnd_end_half_hidden)
k apps/web/dist/ws.js "B.msg = r.stopped === false ? {" "B.msg = r.stopped === 0 ? {"
# SP15 another site's AI is listed here (red on bnd_other_site_shown)
k apps/web/dist/ws.js "filter((b) => b.site === code && b.code !== 'site_not_bound')" "filter((b) => b.code !== 'site_not_bound')"
# SP16 an AI opens on a stopped site (red on bnd_stopped_site_opens)
k apps/web/dist/ws.js "L.map((b) => bndRow(b, !!off))" "L.map((b) => bndRow(b, false))"
# SP17 an unbound AI still wears the site's tag (red on bnd_tag)
k apps/web/dist/ws.js "return b && b.code !== 'site_not_bound' ?" "return b ?"
# SP18 an older aibd loses its button (red on bnd_not_wired)
k apps/web/dist/ws.js "const bind = typeof bndCan === 'function' && bndCan() && !!ezSiteCode(s);" "const bind = !!ezSiteCode(s);"
# SP19 a word is missing in one language (red on bnd_words_four_languages)
k apps/web/dist/ws.js "site_stopped: '網站停著。請先恢復網站', " ""
# SP20 aibd gives a reason the page has no words for (red on bnd_code_without_words)
k crates/aibd/src/site_bind.rs "pub const NOT_BOUND: &str = \"site_not_bound\";" "pub const NOT_BOUND: &str = \"site_bind_none\";"
# SP21 an AI that aibd stopped just looks stopped (red on bnd_stop_not_said)
k apps/web/dist/ws.js "\${!run && b.stopped && !C ?" "\${false ?"
# SP22 a fingerprint is offered on a record nobody signed (red on bnd_finger_on_an_untrusted_record)
k apps/web/dist/ws.js "C.renew ? ['renew', 'again'] : ['end', 'end'];" "['renew', 'again'];"
# SP23 and is sent when asked for all the same (red on bnd_renew_sent_anyway)
k apps/web/dist/ws.js "C.st !== 'changed' || !C.renew || C.busy" "C.st !== 'changed' || C.busy"
# SP24 the file in the way is not named (red on bnd_file_not_named)
k apps/web/dist/ws.js "if (r.file) C.text = bndW('file', { f: r.file });" ""
# SP25 aibd's yes to a new fingerprint is not read (red on bnd_changed_not_shown)
k apps/web/dist/ws.js "renew: r.renew === true, changes" "changes"
# SP26 stopped in its chat, it still runs here (red on bnd_stopped_in_chat_still_runs)
k apps/web/dist/ws.js "const bndRun = (b) => { const s = seatById(b.seat); return s ? !isStopped(s) : b.running === true; };" "const bndRun = (b) => b.running === true;"
# SP27 why it stopped is not read (red on bnd_list_not_read_on_stop)
k apps/web/dist/ws.js "if (d && d !== B.live) setTimeout(bndLoad, 0);" "if (d && d === B.live) setTimeout(bndLoad, 0);"
# SP28 one difference is read over and over (red on bnd_list_read_over_and_over)
k apps/web/dist/ws.js "if (d && d !== B.live) setTimeout(bndLoad, 0);" "if (d) setTimeout(bndLoad, 0);"
# SP29 a first read that failed is the last (red on bnd_no_way_to_read_again)
k apps/web/dist/ws.js "\${!B.d && B.err ? \`<button" "\${false ? \`<button"
# SP30 the button to read again does nothing (red on bnd_read_again_does_nothing)
k apps/web/dist/ws.js "if (k === 'reread') return bndLoad();" "if (k === 'reread') return undefined;"
# SP31 an answer that was lost is not looked up (red on bnd_lost_answer_not_looked_up)
k apps/web/dist/ws.js "if (lost) await bndLoad();" ""
# SP32 a lost answer gets a new key: one more AI is bound (red on bnd_new_key_after_a_lost_answer)
k apps/web/dist/ws.js "if (!lost) F.key = idem();" "F.key = idem();"
# SP33 a no keeps the key (red on bnd_key_kept_after_a_no)
k apps/web/dist/ws.js "if (!lost) F.key = idem();" ""
# SP34 bound, and it says it is not sure (red on bnd_bound_not_seen)
k apps/web/dist/ws.js "&& b.persona === F.pick && !had.has(b.seat))" "&& b.persona === F.pick && had.has(b.seat))"
# SP35 one that waits for its turn can be opened again (red on bnd_queued_still_off)
k apps/web/dist/ws.js "return s ? !isStopped(s) : b.running === true;" "return s ? (lastSession(b.seat) || {}).state === 'running' : b.running === true;"
# SP36 it goes on after its right ended, and the page does not say so (red on bnd_still_runs_hidden)
k apps/web/dist/ws.js "site_bind_still_runs: '這個 AI 的權限剛才變了或已解除,不能再改這個站;但程式還沒停下來,請到對話按停止'" "site_bind_still_runs: '這個 AI 的權限剛才變了或已解除,不能再改這個站'"
