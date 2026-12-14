#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# EH1-EH2 (12-10, customer SSH P4-a): the customer entry asks whose the site is before anything about its SSH keys
# (a site of another customer or outside the key's --sites is refused the same), and answers "not available yet"
# as 3 until the host does it (4 is a key change put back). Each knife must turn its own test red. Run from the
# repo root.
set -eo pipefail
set -eu
eh() { python3 -I scripts/knife.py crates/aib-cloud-host/src/customercmd.rs "$1" "$2" \
         --expect-fail "customercmd::tests::a_site_s_ssh_keys_are_checked_then_not_available_yet" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "customercmd::tests::a_site_s_ssh_keys_are_checked_then_not_available_yet"; }
# EH1 any site is taken as theirs (red on ssh_key_other_tenant_taken)
eh "        let theirs = sites.iter().any(|(code, _)| code == site);" "        let theirs = sites.iter().any(|(code, _)| code == site) || !site.is_empty();"
# EH2 "not available yet" is 4, a put-back's code (red on ssh_key_not_3)
eh "const SSH_KEY_NOT_YET: u8 = 3;" "const SSH_KEY_NOT_YET: u8 = 4;"
