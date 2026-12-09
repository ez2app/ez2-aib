#!/usr/bin/env bash
# aib-knives: os=any
# SK1–SK31 (12-09 / 12-10, P4-b against the draft P4 API and the frozen P2a-0 r4): the site card's SSH key panel. A private key is refused in the paste,
# typing and send paths; only 「kind base64」 is sent, never member or tenant; owners remove any key, admins only their own;
# a key within 14 days is marked; the config block needs an own working key; acts are gated on version.acts.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SK1 a bare openssh-key-v1 body is no longer seen as private (red on sshk_private_not_caught)
k apps/web/dist/ws.js "return ezPriv(s) || s.startsWith('b3BlbnNzaC1rZXktdjE'); };" "return ezPriv(s); };"
# SK2 the comment is sent along (red on sshk_comment_kept)
k apps/web/dist/ws.js "return m ? m[1] + ' ' + m[2] : '';" "return m ? s : '';"
# SK3 an over-long line is taken (red on sshk_bad_line_taken)
k apps/web/dist/ws.js "if (!s || s.length > SSHK_TEXT_MAX || /[\r\n]/.test(s)) return '';" "if (!s || /[\r\n]/.test(s)) return '';"
# SK4 the send path no longer checks for a private key again (red on sshk_send_time_private)
k apps/web/dist/ws.js "if (sshkPriv(K.draft)) { K.draft = ''; K.msg = { bad: true, text: SSHK_E.private_key_refused }; }" ""
# SK5 the request carries a member (red on sshk_request_body)
k apps/web/dist/ws.js "{ host_id: id, site_code: sc, public_key: K.chk.pub, expect_fp: K.chk.fp, days }" "{ host_id: id, site_code: sc, public_key: K.chk.pub, expect_fp: K.chk.fp, days, member: '' }"
# SK6 any day count is sent (red on sshk_request_body)
k apps/web/dist/ws.js "const days = SSHK_DAYS.includes(Number(K.days)) ? Number(K.days) : 90;" "const days = Number(K.days) || 90;"
# SK7 an admin gets a remove button on everyone's key (red on sshk_admin_removes_others)
k apps/web/dist/ws.js "const me = G.you ? G.you.member : '', owner" "const me = G.you ? 'm-own' : '', owner"
# SK8 a key within 14 days is not marked (red on sshk_soon_not_marked)
k apps/web/dist/ws.js "soon = !k.revoked && !gone && left !== null && left <= SSHK_SOON;" "soon = !k.revoked && !gone && left !== null && left <= 0;"
# SK9 the config block shows without an own working key (red on sshk_config_without_own_key)
k apps/web/dist/ws.js "C = mine ? sshkCfg(G, sc, mine.kind) : null;" "C = sshkCfg(G, sc, 'ssh-ed25519');"
# SK10 known_hosts lines are not checked (red on sshk_take_filter)
k apps/web/dist/ws.js "/^(ssh-ed25519|ecdsa-sha2-nistp256|ssh-rsa) [A-Za-z0-9+/]+={0,2}\$/.test(x)" "x.length > 0"
# SK11 a pasted private key goes into the box (red on sshk_paste_not_caught)
k apps/web/dist/ws.js "if (sshkPriv(v)) { e.preventDefault(); e.stopPropagation(); sshkRefuse(t); } }, true);" "}, true);"
# SK12 an editor gets the panel (red on sshk_gate)
k apps/web/dist/ws.js "(h.role === 'owner' || h.role === 'admin');" "(h.role === 'owner' || h.role === 'admin' || h.role === 'editor');"
# SK13 the request asks for the owner check again (Q2 (b) says it does not) (red on sshk_request_asks_owner_check)
k apps/web/dist/ws.js "      const r = await act('site_ssh_key_request', {" "      const r = await fingerAct('site_ssh_key_request', {"
# SK14 the days left use the page's own clock, not aibd's now (red on sshk_now_from_page_clock)
k apps/web/dist/ws.js "const sshkNow = (now) => (Number.isFinite(now) ? now : Date.now());" "const sshkNow = (now) => Date.now();"
# SK15 a remove that only failed to drop old connections is shown as a failure (red on sshk_disconnect_failed_as_fail)
k apps/web/dist/ws.js "{ bad: !sshkGone(e), text: sshkErr(e) || ezWhy(e) }; if (sshkGone(e)) {" "{ bad: true, text: sshkErr(e) || ezWhy(e) }; if (false) {"
# SK16 expiry is judged by whole days again, which never go below 0 (red on sshk_now_from_page_clock first, then sshk_just_expired_shown_as_left)
k apps/web/dist/ws.js "gone = !k.revoked && sshkOver(k.expires, G.now), soon = !k.revoked && !gone && left !== null && left <= SSHK_SOON;" "gone = !k.revoked && left !== null && left < 0, soon = !k.revoked && left !== null && left >= 0 && left <= SSHK_SOON;"
# SK17 the config names one key file whatever the key kind (red on sshk_identity_file_kind)
k apps/web/dist/ws.js "const IDF = \`  IdentityFile \${SSHK_IDF[kind] || SSHK_IDF['sk-ssh-ed25519@openssh.com']}\`;" "const IDF = '  IdentityFile ~/.ssh/id_ed25519_sk';"
# SK18 the site code goes into the Host name unchecked (red on sshk_config_host_name_unchecked)
k apps/web/dist/ws.js "if (!S1 || !/^[a-z0-9-]{1,40}\$/.test(String(sc || ''))) return null;" "if (!S1) return null;"
# SK19 a failed read gives no retry button (red on sshk_read_fail_no_retry)
k apps/web/dist/ws.js "\${K.err && !K.ld ? \`<button type=\"button\" class=\"k sm2\" data-ssk=\"retry\" \${at}>\${esc(sshkW('retry'))}</button>\` : ''}" ""
# SK20 the host's rolledback:<word> is not read as rolled_back (red on sshk_r2_error_words)
k apps/web/dist/ws.js ".map((c) => (typeof c !== 'string' ? c : /^rolledback:/.test(c) ? 'rolled_back' : /^stuck:/.test(c) ? 'host_stuck' : c.replace(/^(refused|unread):/, '')))" ""
# SK21 a remove that left hand-made lines says nothing about them (red on sshk_legacy_lines_not_said)
k apps/web/dist/ws.js "K.msg = Number.isInteger(r.legacy_lines) && r.legacy_lines > 0 ? { text: sshkW('legacyNote') } : null;" "K.msg = null;"
# SK22 the host's refused: / unread: / stuck: prefixes are not taken off (red on sshk_host_prefixes)
k apps/web/dist/ws.js "/^stuck:/.test(c) ? 'host_stuck' : c.replace(/^(refused|unread):/, '')" "c"
# SK23 a remove that failed mid-way (hop_failed and the like) is not shown as stuck (red on sshk_host_prefixes)
k apps/web/dist/ws.js ", host_stuck: ['jump_keys', 'ct_keys', 'roster_write', 'hop_failed'] };" " };"
# SK24 a list with no jump host leaves the config out without a word (red on sshk_no_jump_not_said)
k apps/web/dist/ws.js "\${mine && !C && G.noJump ? " "\${false && G.noJump ? "
# SK25 the host's "not available yet" has no sentence of its own (red on sshk_not_yet_word)
k apps/web/dist/ws.js "    not_available_yet: '主機這邊還沒開放在這裡管理 SSH 金鑰,開放之前請聯絡客服'," "    not_available_yet_: '',"
# SK26 the owner's confirm card for a key removal shows the act's inner name (red on fpc_sshk_remove_words)
k apps/web/dist/ws.js "    site_ssh_key_remove: (b) => ['撤銷網站 ' + String(b.site_code || '') + ' 的一把 SSH 金鑰'," "    site_ssh_key_remove_: (b) => ['撤銷網站 ' + String(b.site_code || '') + ' 的一把 SSH 金鑰',"
# SK27 the removal card names the site by its code alone, not the domain the customer knows (red on fpc_sshk_remove_domain)
k apps/web/dist/ws.js "nm = K && K.dom ? K.dom + '(' + sc + ')' : sc;" "nm = sc;"
# SK28 the panel no longer keeps the site's domain for the card (red on sshk_domain_not_kept)
k apps/web/dist/ws.js "    if (s && typeof s.domain === 'string') K.dom = ezDom(s.domain);" "    if (false) K.dom = '';"
# SK29 the config block wraps mid-word again (red on sshk_cfg_wraps)
k apps/web/dist/ws.css "white-space:pre;overflow-x:auto;max-width:100%;" "white-space:pre-wrap;word-break:break-all;"
# SK30 days left round up again, saying a day more than there is (red on sshk_soon_not_marked)
k apps/web/dist/ws.js "Math.max(0, Math.floor((ms - sshkNow(now)) / 864e5))" "Math.max(0, Math.ceil((ms - sshkNow(now)) / 864e5))"
# SK31 under a day is said in days, not hours (red on sshk_last_day_not_soon)
k apps/web/dist/ws.js "soon ? (left >= 1 ? sshkW('soon', left) :" "soon ? (true ? sshkW('soon', left) :"
