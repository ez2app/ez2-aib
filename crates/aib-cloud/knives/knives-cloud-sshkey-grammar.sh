#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# EG1-EG4 (12-10, customer SSH P4-a): a site's SSH keys in the customer grammar. Only owner and admin may ask; a
# request lives 1 to 365 days, written without a leading 0; the customer side does not list it until the host
# does it. Each knife must turn its own test red. Run from the repo root.
set -eo pipefail
set -eu
eg() { python3 -I scripts/knife.py crates/aib-cloud/src/customer.rs "$1" "$2" \
         --expect-fail "customer::tests::a_site_s_ssh_keys_are_three_words_and_the_admin_s" \
         -- cargo test -p aib-cloud --locked --lib "customer::tests::a_site_s_ssh_keys_are_three_words_and_the_admin_s"; }
# EG1 any role may ask about a site's keys (red on ssh_key_not_admin_only)
eg "            OwnerRequest::SshKey { .. } => Operation::Administer," "            OwnerRequest::SshKey { .. } => Operation::ReadPrivate,"
# EG2 a request past 365 days is taken (red on ssh_key_line_taken 366)
eg "                            .filter(|d| ok && (1..=SSH_KEY_DAYS_MAX).contains(d))" "                            .filter(|d| ok && *d >= 1)"
# EG3 a day count with a leading 0 is taken (red on ssh_key_line_taken 090)
eg "                            && !days.starts_with('0');" "                            && !days.is_empty();"
# EG4 the customer side lists it before the host does it (red on ssh_key_offered_before_the_host)
eg "            OwnerRequest::SshKey { .. } => false," "            OwnerRequest::SshKey { .. } => true,"
