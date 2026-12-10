#!/usr/bin/env bash
# aib-knives: os=any
# SG1–SG9: the sites of one main domain shown together, with "add subsite" on the group.
# SG1–SG2 turn the_site_rows_say_their_main_domain red, the others the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs),
# each on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
r() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_site_rows_say_their_main_domain \
  -- cargo test -p aibd --locked --lib the_site_rows_say_their_main_domain; }
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SG1 the last two labels, not the suffix list (red on main_domain_by_suffix)
r crates/aibd/src/ez2_host.rs "let keep = aib_cloud::custom_domain::icann_suffix_len(&labels) + 1;" "let keep = 2;"
# SG2 the page's rows do not say it (red on main_domain_on_row)
r crates/aibd/src/ez2_host.rs "Some((\"sites\", grouped(sites_of(lines))))" "Some((\"sites\", sites_of(lines)))"
# SG3 the main site is not first in its group (red on site_groups_by_main)
k apps/web/dist/ws.js "l.filter((s) => s.domain === main).concat(l.filter((s) => s.domain !== main))" "l"
# SG4 a row that cannot be read is dropped (red on site_groups_unreadable_kept)
k apps/web/dist/ws.js ".concat(rest ? [{ main: '', sites: rest }] : [])" ".concat(rest ? [{ main: '', sites: [] }] : [])"
# SG5 the form opens away from its group (red on subsite_form_in_its_group)
k apps/web/dist/ws.js "here = !!(g.main && L && L.main === g.main)" "here = false"
# SG6 any name is sent (red on subsite_name_checked)
k apps/web/dist/ws.js "if (n.err) { L.err = ezW(n.err); L.code = ''; render(); return true; }" ""
# SG7 a refusal loses the typed name (red on subsite_form_lost_on_refusal)
k apps/web/dist/ws.js "mode === 'create' && R.lc && R.lc.base ?" "false ?"
# SG8 a longer zone of the host is not used (red on subsite_zone_longer_than_main)
k apps/web/dist/ws.js ".find((z) => z && z.endsWith('.' + main)) || main)" ".find(() => false) || main)"
# SG9 the domain is sent without the group's own (red on subsite_uses_its_own_card)
k apps/web/dist/ws.js "L.domain = n.name + '.' + L.base;" "L.domain = n.name;"
