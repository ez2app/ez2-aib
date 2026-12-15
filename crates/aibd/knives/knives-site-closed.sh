#!/usr/bin/env bash
# aib-knives: os=unix
# SC1–SC6: a site's container is given to no partner in this release, also one a registration left
# on a seat before: not opened, not started again, never run on (ssh never started); a container a
# person added still is; the page says why.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# SC1 a run goes to a site's container (red on site_container_run_on)
python3 -I scripts/knife.py crates/aibd/src/host_exec.rs '        if !crate::managed_test::partner_source(&row) {' '        if !crate::managed_test::partner_source(&row) && row.via.is_none() {' \
  --expect-fail host_exec::tests::a_site_s_container_on_a_seat_is_never_run_on -- cargo test -p aibd --locked --lib host_exec::tests::a_site_s_container_on_a_seat_is_never_run_on
# SC2 a seat opens on a site's container (red on site_container_opened)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    if !rows.iter().all(crate::managed_test::partner_source) {' '    if rows.is_empty() {' \
  --expect-fail a_site_s_container_opens_no_seat_and_one_on_a_seat_starts_it_no_more -- cargo test -p aibd --locked --test host_seat_site_closed
# SC3 a seat with a site's container on it starts again (red on site_container_restarted)
python3 -I scripts/knife.py crates/aibd/src/repos.rs '    if !rows.iter().all(crate::managed_test::partner_source) {' '    if rows.is_empty() {' \
  --expect-fail a_site_s_container_opens_no_seat_and_one_on_a_seat_starts_it_no_more -- cargo test -p aibd --locked --test host_seat_site_closed
# SC4 the partner's own test machine is refused too (red on added_container_refused)
python3 -I scripts/knife.py crates/aibd/src/managed_test.rs '    h.source == PARTNER_SOURCE' '    h.source == "manual"' \
  --expect-fail host_exec::tests::a_site_s_container_on_a_seat_is_never_run_on -- cargo test -p aibd --locked --lib host_exec::tests::a_site_s_container_on_a_seat_is_never_run_on
# SC5 the page calls it a host that is not there (red on site_closed_not_said)
python3 -I scripts/knife.py apps/web/dist/ws.js "    if (e.code === 'host_site_container_closed' ||" "    if (false ||" \
  --expect-fail the_page_is_checked_without_a_browser -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# SC6 a container no page made is given (red on manual_container_opened)
python3 -I scripts/knife.py crates/aibd/src/managed_test.rs '    h.source == PARTNER_SOURCE' '    h.source == PARTNER_SOURCE || h.source == "manual"' \
  --expect-fail a_site_s_container_opens_no_seat_and_one_on_a_seat_starts_it_no_more -- cargo test -p aibd --locked --test host_seat_site_closed
echo "KNIVES-OK site-closed 6"
