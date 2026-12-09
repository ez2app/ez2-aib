#!/usr/bin/env bash
# aib-knives: os=any
# SK1–SK12 (12-09, P4-b against the draft P4 API): the site card's SSH key panel. A private key is refused in the paste,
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
# SK3 a second line is taken (red on sshk_bad_line_taken)
k apps/web/dist/ws.js "if (!s || s.length > SSHK_TEXT_MAX || /[\r\n]/.test(s)) return '';" "if (!s || s.length > SSHK_TEXT_MAX) return '';"
# SK4 the send path no longer checks for a private key again (red on sshk_send_time_private)
k apps/web/dist/ws.js "if (sshkPriv(K.draft) || sshkPub(K.draft) !== K.chk.pub) {" "if (sshkPub(K.draft) !== K.chk.pub) {"
# SK5 the request carries a member (red on sshk_request_body)
k apps/web/dist/ws.js "{ host_id: id, site_code: sc, public_key: K.chk.pub, expect_fp: K.chk.fp, days }" "{ host_id: id, site_code: sc, public_key: K.chk.pub, expect_fp: K.chk.fp, days, member: '' }"
# SK6 any day count is sent (red on sshk_request_body)
k apps/web/dist/ws.js "const days = SSHK_DAYS.includes(Number(K.days)) ? Number(K.days) : 90;" "const days = Number(K.days) || 90;"
# SK7 an admin gets a remove button on everyone's key (red on sshk_admin_removes_others)
k apps/web/dist/ws.js "(owner || k.member === me) && hasAct('site_ssh_key_remove') === true" "(owner || !!me) && hasAct('site_ssh_key_remove') === true"
# SK8 a key within 14 days is not marked (red on sshk_soon_not_marked)
k apps/web/dist/ws.js "left >= 0 && left <= SSHK_SOON," "left >= 0 && left <= 0,"
# SK9 the config block shows without an own working key (red on sshk_config_without_own_key)
k apps/web/dist/ws.js "C = mineOn ? sshkCfg(G, sc) : null;" "C = sshkCfg(G, sc);"
# SK10 known_hosts lines are not checked (red on sshk_config_shape)
k apps/web/dist/ws.js "/^(ssh-ed25519|ecdsa-sha2-nistp256|ssh-rsa) [A-Za-z0-9+/]+={0,2}\$/.test(x)" "x.length > 0"
# SK11 a pasted private key goes into the box (red on sshk_paste_not_caught)
k apps/web/dist/ws.js "if (sshkPriv(v)) { e.preventDefault(); e.stopPropagation(); sshkRefuse(t); } }, true);" "}, true);"
# SK12 an editor gets the panel (red on sshk_gate)
k apps/web/dist/ws.js "(h.role === 'owner' || h.role === 'admin');" "(h.role === 'owner' || h.role === 'admin' || h.role === 'editor');"
