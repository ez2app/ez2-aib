#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# EP1-EP3 (6770f 12-03, ebab8 12:43 / 13:32 pv15 1): the archive asks, before anything changes, whether the entry can
# serve the suspension page (a non-empty regular file the caddy account can read inside the entry CT), and refuses
# with nothing written when it cannot. Each knife must turn its test red. Run from the repo root.
set -euo pipefail
ar() { python3 -I scripts/knife.py crates/aib-cloud-host/src/site_archive.rs "$1" "$2" \
         --expect-fail "site_archive::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "site_archive::tests::$3"; }
pr() { python3 -I scripts/knife.py crates/aib-cloud-host/src/probe.rs "$1" "$2" \
         --expect-fail "probe::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "probe::tests::$3"; }
# EP1 the archive asks for the page but goes on without it
ar '                if let Err(why) = host.page_ready() {' \
   '                if let Err(why) = host.page_ready().or_else(|_| Ok::<(), String>(())) { // knife' \
   a_missing_suspension_page_refuses_before_anything_changes
# EP2 the page asked for as root, not as the caddy account
pr '        "exec", EDGE_CT, "--", "runuser", "-u", "caddy", "--", "test", "-f", page, "-a", "-s",' \
   '        "exec", EDGE_CT, "--", "test", "-f", page, "-a", "-s", // knife' \
   the_page_check_asks_the_entry_as_caddy
# EP3 an unreadable page let through
pr '        page, "-a", "-r", page,' \
   '        page, // knife' \
   the_page_check_asks_the_entry_as_caddy
