#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# RL1-RL2 (6770f 12-02, ebab8 06:38 / f163c): the gate's owner `sites` answer gives a `remove` line (the permanent-removal
# button) only for a site root's marker says is archived, and `yes` only when it is stopped. The archive and remove
# loops read the marker with the same line, so these knives anchor on the remove loop's own `if`. Each knife must
# turn the test red. Run from the repo root.
set -eo pipefail
set -eu
rl() { python3 -I scripts/knife.py crates/aib-cloud-host/src/gate.rs "$1" "$2" --expect-fail "gate::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "gate::tests::$3"; }
# RL1 a site not archived gets a remove line (the marker check always true)
rl '                    if archived {' \
   '                    if archived || !archived { // knife' \
   the_owners_site_list_says_which_sites_may_be_archived
# RL2 an archived site still running is offered removal
rl '                        let can = if stopped { "yes" } else { "no" };' \
   '                        let can = if stopped || !stopped { "yes" } else { "no" }; // knife' \
   the_owners_site_list_says_which_sites_may_be_archived
