#!/usr/bin/env bash
# aib-knives: os=any
# Custom screen, the page half (user.css only; the archive / route / web_source knives are aibd's):
# CS1 the built-in page has a one-click way back, CS2 the built-in page never loads the user's style,
# CSF1 a style with @import or @font-face is not used, CSF4 the look-only tab writes nothing,
# CSP1-CSP4 the pairing screen, the public variables, escaped at-rules and the act gate. All turn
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
k apps/web/dist/usercss.js "  if (!paired) { U.state = 'unpaired'; return; }" "  if (false) { U.state = 'unpaired'; return; }"
# CSP2 a public variable is gone from the built-in style (red on public_var_missing)
k apps/web/dist/ws.css "  --left-w:.92fr; --font:15px; --radius:10px;" "  --font:15px; --radius:10px;"
# CSP3 an escaped at-rule slips past the check (red on font_or_import_loaded)
k apps/web/dist/usercss.js "    if (/@[\w-]*\\\\/.test(s)) return 'escaped_at_rule';" ""
# CSP4 a write goes to an AIB without the act (red on branch_only_act_not_gated)
k apps/web/dist/ws.js "    if (!csCan(type)) return;" ""
