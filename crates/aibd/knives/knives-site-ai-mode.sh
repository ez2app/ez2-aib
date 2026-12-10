#!/usr/bin/env bash
# aib-knives: os=any
# SM1–SM4: "edit this site with AI" opened the partner dialog in site mode, and the dialog's own defaults then changed the mode,
# so the AI that opened could not push to the site.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SM1 the default mode replaces it (red on site_ai_mode_lost_to_default)
k apps/web/dist/ws.js "A.sites = [code]; A.dflt = true; apPick" "A.sites = [code]; apPick"
# SM2 a plan replaces it (red on site_ai_mode_lost_to_plan)
k apps/web/dist/ws.js "if (p.mode && !(A.sites && A.sites.length)) A.mode = p.mode;" "if (p.mode) A.mode = p.mode;"
# SM3 the first-time defaults replace it on a new computer (red on site_ai_mode_lost_on_new_computer)
k apps/web/dist/ws.js "A.dflt = true; apPick(A, 'custom:0'); }" "A.dflt = true; }"
# SM4 the button on the site's row does not use it (red on site_ai_start_not_wired)
k apps/web/dist/ws.js "ssStart(S.add, so.dataset.ssopen); }" "S.add.sites = [so.dataset.ssopen]; }"
