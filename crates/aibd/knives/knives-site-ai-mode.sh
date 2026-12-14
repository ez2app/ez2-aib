#!/usr/bin/env bash
# aib-knives: os=any
# SM1–SM8: "edit this site with AI" opened the partner dialog in site mode, and the dialog's own defaults then changed the mode,
# so the AI that opened could not push to the site.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SM1 the default mode replaces it (red on site_ai_mode_lost_to_default)
k apps/web/dist/ws.js "A.siteDom = dom || ''; A.dflt = true;" "A.siteDom = dom || '';"
# SM2 a plan replaces it (red on site_ai_mode_lost_to_plan)
k apps/web/dist/ws.js "if (p.mode && !(A.sites && A.sites.length)) A.mode = p.mode;" "if (p.mode) A.mode = p.mode;"
# SM3 the first-time defaults replace it on a new computer (red on site_ai_mode_lost_on_new_computer)
k apps/web/dist/ws.js "A.dflt = true; apPick(A, 'custom:0'); }" "A.dflt = true; }"
# SM4 the button on the site's row does not use it (red on site_ai_start_not_wired)
k apps/web/dist/ws.js "ssStart(S.add, so.dataset.ssopen, so.dataset.sscard, so.dataset.ssdom); }" "S.add.sites = [so.dataset.ssopen, so.dataset.sscard, so.dataset.ssdom]; }"
# SM5 the open does not say which card the site is on (red on site_seat_one_site_page)
k apps/web/dist/ws.js "body.sites = ss; body.site_card = A.siteCard || ''; }" "body.sites = ss; }"
# SM6 the button can be pressed on Windows (red on site_ai_open_on_windows)
k apps/web/dist/ws.js ": typeof ssWin === 'function' && ssWin() ?" ": false ?"
# SM7 a refusal is shown as a code (red on site_ai_refusal_not_shown)
k apps/web/dist/ws.js "else if (body0 && body0.mode === 'site' && ssErr(rgCode(e)))" "else if (false)"
# SM8 what the person types in the dialog's own chat replaces it, "push" even with full access (red on site_ai_proposal_other_mode)
k apps/web/dist/ws.js "if (A.sites && A.sites.length) Object.assign(pr, { mode: 'site', host: false });" ""
