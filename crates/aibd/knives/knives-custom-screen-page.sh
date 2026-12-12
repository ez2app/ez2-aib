#!/usr/bin/env bash
# aib-knives: os=any
# Custom screen, the page half (user.css only; the archive / route / web_source knives are aibd's):
# CS1 the built-in page has a one-click way back, CS2 the built-in page never loads the user's style,
# CSF1 a style with @import or @font-face is not used, CSF4 the look-only tab writes nothing,
# CSP1-CSP19 the pairing screen, the public variables, escaped at-rules, the act gate and the look-only
# tab's one-time code (taken out of the address, the copied pairing dropped, the opener cut), a style read whole and only in UTF-8, and the versions table kept off the .r pill. All turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# CS1 the built-in page has no way back to the built-in look (red on builtin_page_without_restore)
k apps/web/dist/ws.js "    if (!csMine()) return '';" "    return '';"
# CS2 the built-in page loads the user's style (red on builtin_loads_user_css)
k apps/web/dist/usercss.js "  if (builtin) { U.state = 'builtin'; return; }" "  if (false) { U.state = 'builtin'; return; }"
# CSF1 a style with @import or @font-face is used (red on font_or_import_loaded)
k apps/web/dist/usercss.js "    if (why) { U.state = 'refused'; U.why = why; return; }" "    if (false) { U.state = 'refused'; U.why = why; return; }"
# CSF4 the look-only tab sends writes (red on look_page_can_write)
k apps/web/dist/ws.js "    if (LOOK && method !== 'GET' &&" "    if (false && LOOK && method !== 'GET' &&"
# CSP1 the pairing screen loads the user's style (red on pairing_page_loads_user_css)
k apps/web/dist/usercss.js "  if (!U.cred()) { U.state = 'unpaired'; return; }" "  if (false) { U.state = 'unpaired'; return; }"
# CSP2 a public variable is gone from the built-in style (red on public_var_missing)
k apps/web/dist/ws.css "  --left-w:.92fr; --font:15px; --radius:10px;" "  --font:15px; --radius:10px;"
# CSP3 an escaped at-rule slips past the check (red on font_or_import_loaded)
k apps/web/dist/usercss.js "    if (/@[\w-]*\\\\/.test(s)) return 'escaped_at_rule';" ""
# CSP4 a write goes to an AIB without the act (red on cs_ungated_write; before aibd had web_* it was branch_only_act_not_gated)
k apps/web/dist/ws.js "    if (!csCan(type)) return;" ""
# CSP5 the look-only tab keeps the pairing copied from the tab that opened it (red on preview_keeps_main_credential)
k apps/web/dist/usercss.js "    if (m || t0.indexOf('aibpv_') !== 0) { try { sessionStorage.removeItem(KEY); } catch (e) { /* 沒有 */ } }" ""
# CSP6 the one-time code stays in the address (red on preview_code_not_redeemed)
k apps/web/dist/usercss.js "    try { history.replaceState(null, '', p + (location.search || '')); } catch (e) { /* 舊瀏覽器:下一行重載也會拿掉 */ }" ""
# CSP7 the look-only tab keeps a handle on the tab that opened it (red on preview_not_opened)
k apps/web/dist/ws.js "      try { w.opener = null; } catch (e) { /* 舊瀏覽器 */ }" ""
# CSP8 any code aibd gives goes into the address as it is (red on preview_bad_code_opened)
k apps/web/dist/ws.js "/^aibpv_[A-Za-z0-9_-]{8,200}\$/.test(r.code) ? r.code : '';" "true ? r.code : '';"
# CSP9 the one place that reads the pairing hands a full pairing to the look-only tab (red on tree_sends_main_credential_in_look)
k apps/web/dist/usercss.js "  U.cred = function () { var t = rawCred(); return look && t.indexOf('aibpv_') !== 0 ? '' : t; };" "  U.cred = function () { return rawCred(); };"
# CSP10 the page reads the pairing itself, past the one place (afb95 REVIEW-spec r4 L1-2; red on credential_read_outside_one_place)
k apps/web/dist/ws.js "  const token = () => CSU.cred();" "  const token = () => { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } };"
# CSP11 the tree reader reads the pairing itself (red on tree_sends_main_credential_in_look)
k apps/web/dist/tree.js "  const token = () => (window.AIB_USER_CSS && typeof window.AIB_USER_CSS.cred === 'function' ? window.AIB_USER_CSS.cred() : '');" "  const token = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };"
# CSP12 the new tab keeps the pairing copied into it until the look page runs (afb95 REVIEW-spec r4 L1-1; red on preview_tab_not_cleared)
k apps/web/dist/ws.js "    if (w) { try { w.sessionStorage.clear(); if (w.sessionStorage.length !== 0) throw new Error('kept'); }" "    if (false) { try { w.sessionStorage.clear(); if (w.sessionStorage.length !== 0) throw new Error('kept'); }"
# CSP13 comments are stripped before the search, so a "/*" in a string hides what follows (aeb5c REVIEW-custom-screen-aibd M1; red on comment_mention_loaded)
k apps/web/dist/usercss.js "    var s = String(t);" "    var s = String(t).replace(/\/\*[\s\S]*?(?:\*\/|\$)/g, ' ');"
# CSP14 bytes that are not UTF-8 are read anyway (aeb5c M1; red on not_utf8_loaded_bad_utf8)
k apps/web/dist/usercss.js "new TextDecoder('utf-8', { fatal: true })" "new TextDecoder('utf-8', { fatal: false })"
# CSP15 a NUL or ESC in the style passes (aeb5c M1; red on not_utf8_loaded_nul)
k apps/web/dist/usercss.js "    if (/[\u0000\u001b]/.test(s)) return 'not_utf8';" ""
# CSP16 another @charset passes (aeb5c M1; red on not_utf8_loaded_charset)
k apps/web/dist/usercss.js "    if (/@charset/i.test(s) && !(cs && /^utf-8\$/i.test(cs[1]))) return 'not_utf8';" ""
# CSP17 a style not in UTF-8 is told as an @import (red on cs_not_utf8_words)
k apps/web/dist/ws.js "    if (CSU.state === 'refused' && CSU.why === 'not_utf8') out.push(" "    if (false) out.push("
# CSP18 the versions table's right column takes the site-wide .r pill (afb95 68fd N1; red on cs_ver_col_pill)
k apps/web/dist/ws.js '<td class="csr">${isCur' '<td class="r">${isCur'
# CSP19 the right column's own rule goes back to .r (red on cs_ver_col_pill)
k apps/web/dist/ws.css '.cstab .csr{text-align:right}' '.cstab .r{text-align:right}'
