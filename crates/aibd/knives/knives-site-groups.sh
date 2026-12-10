#!/usr/bin/env bash
# aib-knives: os=any
# SG1–SG27: the sites of one main domain shown together, with "add subsite" on the group;
# and the host's own check of what it hides, which the page no longer names.
# SG1–SG2 turn the_site_rows_say_their_main_domain red, SG13–SG14 the_mask_lines_never_reach_the_page, the others the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs),
# each on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
r() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SG1 the last two labels, not the suffix list (red on main_domain_by_suffix)
r the_site_rows_say_their_main_domain crates/aibd/src/ez2_host.rs "let keep = aib_cloud::custom_domain::icann_suffix_len(&labels) + 1;" "let keep = 2;"
# SG2 the page's rows do not say it (red on main_domain_on_row)
r the_site_rows_say_their_main_domain crates/aibd/src/ez2_host.rs "Some((\"sites\", grouped(sites_of(lines))))" "Some((\"sites\", sites_of(lines)))"
# SG3 the main site is listed again below its own row (red on site_groups_by_main)
k apps/web/dist/ws.js "U = g.sites.filter((s) => s !== M)," "U = g.sites,"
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
# SG10 the main site and a subsite look alike (red on main_and_sub_alike)
k apps/web/dist/ws.js "s.domain === g.main ? 'main' : 'sub'" "'sub'"
# SG11 a group without its main site does not say so (red on group_without_main_silent)
k apps/web/dist/ws.js "<small class=\"eznm\">\${esc(ezW('noMain'))}</small>" ""
# SG12 "could not be read" without what (red on ez_bad_code_no_ai_button_missing_row_unread)
k apps/web/dist/ws.js "use || G.usage ? ezMeters(use || {}) :" "use ? ezMeters(use) :"
# SG13 the host's check goes to the page among the lines (red on mask_in_lines)
r the_mask_lines_never_reach_the_page crates/aibd/src/ez2_host.rs "lines.retain(|l| l != \"mask\" && !l.starts_with(\"mask \"));" "lines.retain(|l| l != \"mask\");"
# SG14 the host's check goes to the page in a row (red on mask_in_row)
r the_mask_lines_never_reach_the_page crates/aibd/src/ez2_host.rs "            r[\"main\"] = json!(m);" "            r[\"main\"] = json!(m); r[\"mask\"] = json!(true);"
# SG15 a site the host has not said is no test site is called a subsite (red on subsite_guessed)
k apps/web/dist/ws.js "kind && (kind !== 'sub' || s.stage === false) ?" "kind ?"
# SG16 the three bars are not one row of equal widths (red on meters_not_level)
k apps/web/dist/ws.css ".ezms{flex:1 0 100%;display:grid;" ".ezms{flex:1 0 100%;display:block;"
# SG17 DNS is said to be automatic when the person must set it (red on ez_lc_create_plan_without_hello)
k apps/web/dist/ws.js "S0.dns_impact === EZ_DNS_AUTO ? ezW('siteDnsAuto')" "S0.dns_impact ? ezW('siteDnsAuto')"
# SG18 a subsite's plan is headed "add site" (red on plan_of_a_subsite_called_new_site)
k apps/web/dist/ws.js "bare(L.base ? 'subAdd' : 'siteAdd')" "bare('siteAdd')"
# SG19 a test site the host has not named is counted as a subsite (red on test_sites_counted_by_guess)
k apps/web/dist/ws.js "L.every((s) => typeof s.stage === 'boolean') ?" "L.length ?"
# SG20 folded, a stopped site is not seen (red on fold_hides_a_stopped_site)
k apps/web/dist/ws.js "U.filter((s) => ezHealth(s.health) !== 'ok' || " "U.filter((s) => "
# SG21 folded, a red bar is not seen (red on fold_hides_a_red_bar)
k apps/web/dist/ws.js ".some((x) => x[1] >= 90)).length : 0;" ".some((x) => x[1] >= 900)).length : 0;"
# SG22 what was folded is forgotten (red on fold_not_kept)
k apps/web/dist/ws.js "localStorage.setItem(EZ_FOLD_KEY," "String("
# SG23 "collapse all" leaves some open (red on fold_all_not_all)
k apps/web/dist/ws.js "ezFoldSet(A, !A.every((m) => ezFold().has(m)));" "ezFoldSet(A.slice(0, -1), !A.every((m) => ezFold().has(m)));"
# SG24 the bars turn yellow late (red on ez_open_reads_usage_only_ai_button_levels)
k apps/web/dist/ws.js "pct >= 70 ? ' mid' : ''" "pct >= 81 ? ' mid' : ''"
# SG25 what could not be read looks like 0% (red on ez_null_is_unread)
k apps/web/dist/ws.js "<span class=\"ezm\${no ? ' no' : " "<span class=\"ezm\${no ? '' : "
# SG26 the menu of a group stays open (red on group_menu_stays_open)
k apps/web/dist/ws.js "if (S.ez && S.ez.menu && !x.closest('.ezmenu')) { S.ez.menu = ''; render(); }" ""
# SG27 every running site says so (red on ez_sites_rows_domain_only)
k apps/web/dist/ws.js "\${fine ? '' : \`<i class=\"ezchip" "\${false ? '' : \`<i class=\"ezchip"
# SG28 the box shows no percentage, so 1.8 of 2.0 GB looks red and is yellow (red on ez_site_row_meters)
k apps/web/dist/ws.js "k !== 'uCpu' && pct !== null ? ' · '" "false ? ' · '"
# SG29 the sign for details says nothing (red on ez_site_row_meters)
k apps/web/dist/ws.js "<span class=\"ezcar\" title=\"\${esc(ezW('siteDots'))}\">" "<span class=\"ezcar\">"
