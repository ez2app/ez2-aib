#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SH-R1..R3 (001c4 12-10, DESIGN-gate-signed-ops r3 12.5): a host card with the roster's `ssh` role is answered nothing,
# and neither is an entry key's request for a site or for the customer. Each knife must turn its test red. Run from the
# repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# SH-R1 the gate takes the role
k gate.rs '    if !ROLES.contains(&role) {' '    if !ROLES.contains(&role) && role != "ssh" { // knife' \
  gate::tests::a_card_with_the_ssh_role_is_refused_everything
# SH-R2 a site's request does not ask the role
k customercmd.rs '    roles.iter().any(|r| r.may(request.operation()))' \
  '    roles.iter().any(|r| r.may(request.operation()) || *r == Role::Ssh) // knife' \
  customercmd::tests::the_ssh_role_is_answered_nothing
# SH-R3 the customer's requests do not ask the role
k customercmd.rs '    if !roles.iter().any(|r| r.may(request.operation())) {' \
  '    if !roles.iter().any(|r| r.may(request.operation()) || *r == Role::Ssh) { // knife' \
  customercmd::tests::the_ssh_role_is_answered_nothing
