#!/usr/bin/env bash
# aib-knives: os=any
# LG1-LG28: the page half of the password-free sign-in card (SPEC-site-login-card r7): the link lives
# only in a closure, is opened only on https at the site's own domain, kept at most 120 s, opened on
# the click itself with noopener and dropped after one use, close, another admin or the SSH key card;
# the admin used last is the default; old aibd keeps the grey button; a host that may not have its
# half says so, with a small try-again (LG21-22); a list that was cut says so (LG23-26); a key that cannot be opened or a card that ran out is said (LG27-28). All turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# LG1 the link is copied into page state (red on login_url_in_state)
k apps/web/dist/ws.js "        LG_URL.set(k, { url, t }); K.ready = keep > 0;" "        LG_URL.set(k, { url, t }); K.url = url; K.ready = keep > 0;"
# LG2 the link is written onto the open button (red on login_url_in_dom)
k apps/web/dist/ws.js "data-lg=\"go\" \${at}>\${esc(lgW('open'))}</button>" "data-lg=\"go\" \${at}>\${esc(lgW('open') + ((LG_URL.get(lgKey(h.id, sc)) || {}).url || ''))}</button>"
# LG3 any link is taken (red on login_origin_unchecked)
k apps/web/dist/ws.js "    return u.protocol === 'https:' && !u.username" "    return true || u.protocol === 'https:' && !u.username"
# LG4 a host giving a longer life keeps the link past 120 s (red on login_kept_past_120s)
k apps/web/dist/ws.js "        const keep = Math.max(0, Math.min(Number.isFinite(exp) ? exp - Date.now() : LG_KEEP_MS, LG_KEEP_MS));" "        const keep = Math.max(0, Number.isFinite(exp) ? exp - Date.now() : LG_KEEP_MS);"
# LG5 the timer says expired but keeps the link (red on login_kept_past_120s)
k apps/web/dist/ws.js "t = setTimeout(() => { LG_URL.delete(k); K.ready = false;" "t = setTimeout(() => { K.ready = false;"
# LG6 the card's clicks wait behind other awaits in the click handler (red on login_open_not_sync)
k apps/web/dist/ws.js "    if (x.closest('[data-lg]') && lgClick(x)) return;" "    if (x.closest('[data-lg]') && await Promise.resolve() === undefined && lgClick(x)) return;"
# LG7 the dashboard opens with a handle back to AIB (red on login_open_not_sync)
k apps/web/dist/ws.js "    window.open(u.url, '_blank', 'noopener,noreferrer');" "    window.open(u.url, '_blank');"
# LG8 the link is kept after it was opened (red on login_url_kept)
k apps/web/dist/ws.js "u = LG_URL.get(lgKey(id, sc));" "u = LG_URL.get(lgKey(id, sc)); const lgDrop = () => {};"
# LG9 closing the card keeps the link (red on login_url_kept)
k apps/web/dist/ws.js "} else lgShut(id, sc); render(); }" "} else K.open = false; render(); }"
# LG10 choosing another admin keeps the first one's link (red on login_url_kept)
k apps/web/dist/ws.js "K.sel = v; if (K.ready) { lgDrop(id, sc); K.ready = false; } render();" "K.sel = v; render();"
# LG11 opening the SSH key card keeps the link (red on login_url_kept)
k apps/web/dist/ws.js "K.open = !K.open; if (K.open) lgShut(id, sc); if (K.open && !K.got && K.err)" "K.open = !K.open; if (K.open && !K.got && K.err)"
# LG12 the admin used last is not the default (red on login_default_not_last)
k apps/web/dist/ws.js "    if (G.last && G.admins.some((a) => a.login === G.last)) return { sel: G.last, gone: '' };" ""
# LG13 the last admin gone is not said (red on login_default_not_last)
k apps/web/dist/ws.js "return { sel: G.admins.length ? G.admins[0].login : '', gone: G.last || '' };" "return { sel: G.admins.length ? G.admins[0].login : '', gone: '' };"
# LG14 an aibd without site_login_recent gets the live button (red on login_soon_on_old_aibd)
k apps/web/dist/ws.js "hasAct('site_login_open') === true && hasAct('site_login_recent') === true && !!ezSiteCode(s) && !!h;" "hasAct('site_login_open') === true && !!ezSiteCode(s) && !!h;"
# LG15 the last 10 sign-ins are read before the fold is opened (red on login_recent_open)
k apps/web/dist/ws.js "    try { K.got = lgTake(await act('site_login_admins'," "    try { if (K.rows === undefined) lgRecent(id, sc); K.got = lgTake(await act('site_login_admins',"
# LG16 the check code is not shown while the fingerprint window is up (red on login_code_not_shown)
k apps/web/dist/ws.js "        if (FP_CODE_RE.test(c)) { K.code = c; render(); }" "        if (false) { K.code = c; render(); }"
# LG17 an unknown code is printed as it came (red on login_words_code)
k apps/web/dist/ws.js "    return lgE('_');" "    return cs[0] || lgE('_');"
# LG18 any role gets the card (red on login_role_not_checked)
k apps/web/dist/ws.js "  const lgRoleOk = (h) => !!h && ['owner', 'admin'].includes(h.role);" "  const lgRoleOk = (h) => !!h;"
# LG19 a name from the site keeps its direction marks (red on login_name_not_cleaned)
k apps/web/dist/ws.js "  const lgName = (v) => (typeof v === 'string' ?" "  const lgName = (v) => (typeof v === 'string' ? Array.from(v).slice(0, 60).join('') : '') || (typeof v === 'string' ?"
# LG20 the card's words skip the Windows Hello wording (red on login_words_not_fp_say)
k apps/web/dist/ws.js "  const lgE = (k) => (typeof fpSay === 'function' ? fpSay : (t) => t)(LG_E" "  const lgE = (k) => ((t) => t)(LG_E"
# LG21 a host that may not have its half reads as a list that could not be read (red on login_host_not_ready)
k apps/web/dist/ws.js "B.code, B.reason].includes('ez2_refused');" "B.code, B.reason].includes('ez2_refused_never');"
# LG22 a host that may not have its half loses its small try-again button (red on login_host_not_ready)
k apps/web/dist/ws.js "\${K.err && !K.ld ? \`<button type=\"button\" class=\"k sm2\" data-lg=\"retry\"" "\${K.err && !K.ld && !K.notYet ? \`<button type=\"button\" class=\"k sm2\" data-lg=\"retry\""
# LG23 (aeb5c 12-12 L2) the page drops the host's "there are more" (red on login_more_not_shown)
k apps/web/dist/ws.js "more: r.more === true };" "more: false && r.more === true };"
# LG24 the line is shown for every site (red on login_more_always)
k apps/web/dist/ws.js "more: r.more === true };" "more: true || r.more === true };"
# LG25 an empty list that was cut reads as no administrator at all (red on login_more_empty)
k apps/web/dist/ws.js "esc(lgW(G.more ? 'more' : 'empty'))" "esc(lgW('empty'))"
# LG26 a login not in a cut list reads as no longer an administrator (red on login_not_listed_word)
k apps/web/dist/ws.js "    for (const c of cs) if (c !== '_' && c !== 'finger'" "    if (cs.includes('not_listed')) return lgE('not_admin'); for (const c of cs) if (c !== '_' && c !== 'finger'"
# LG27 a customer's key that cannot be opened reads as "try again later" (red on login_key_word)
k apps/web/dist/ws.js "if (k) return ezErr(EZ_ALIAS[k] || k); }" "if (k && !LG_KEY.length) return ezErr(k); }"
# LG28 an expired card is not said as expired (red on login_key_word ez2_expired)
k apps/web/dist/ws.js "if (k) return ezErr(EZ_ALIAS[k] || k); }" "if (k) return ezErr(k); }"
