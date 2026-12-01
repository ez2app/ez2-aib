#!/usr/bin/env bash
# aib-knives: os=any
# Drift fix (a) for the site-first ssh relay (6770f 12-01, the hop22 cause note, item 28): a
# record that says `hop` asks for the one host-only 22 rule, drift expects it exactly then,
# and a comment after a rule is not part of it. Each knife takes one rule away and must turn
# its own test red on the assertion, not on a build error. Run from the repo root.
set -eu
sk() { python3 -I scripts/knife.py crates/aib-cloud/src/site.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-cloud --locked --lib "$3"; }
qk() { python3 -I scripts/knife.py crates/aib-cloud/src/quarantine.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-cloud --locked --lib "$3"; }
# HF1 a hop site's firewall file lacks the host-only rule
sk '    let hop = if hop {' \
   '    let hop = if hop && !hop { // knife' \
   a_hop_site_lets_the_host_alone_reach_its_22_and_says_so_in_its_record
# HF2 a record saying hop is read as a site without it
sk '        Some(Value::Bool(true)) => spec = spec.with_hop(),' \
   '        Some(Value::Bool(true)) => {} // knife' \
   a_hop_site_lets_the_host_alone_reach_its_22_and_says_so_in_its_record
# HF3 a hop value that is neither true nor false is not named as a gap
sk '    if obj.get("hop").is_some_and(|v| !v.is_boolean()) {' \
   '    if obj.get("hop").is_some_and(|v| !v.is_boolean() && v.is_null()) { // knife' \
   a_hop_site_lets_the_host_alone_reach_its_22_and_says_so_in_its_record
# HF4 drift compares with the file of a site without hop
sk '    let want_fw = spec_firewall(spec);' \
   '    let want_fw = desired_firewall(&spec.fw_group, spec.ssh_port); // knife' \
   drift_expects_the_hop_rule_exactly_when_the_record_says_hop
# HF5 a comment after a rule makes the rule differ
sk '                    .map(|l| l.split_once(" #").map_or(l, |(rule, _)| rule).trim())' \
   '                    .map(str::trim) // knife' \
   drift_expects_the_hop_rule_exactly_when_the_record_says_hop
# HF7 the hop rule after customer ssh's private drop: the host is dropped first (3e53b L1)
sk '    alloc::format!("[OPTIONS]\nenable: 1\npolicy_in: DROP\npolicy_out: DROP\nipfilter: 1\n\n[RULES]\n{hop}{ssh}GROUP {group}\n")' \
   '    alloc::format!("[OPTIONS]\nenable: 1\npolicy_in: DROP\npolicy_out: DROP\nipfilter: 1\n\n[RULES]\n{ssh}{hop}GROUP {group}\n") // knife' \
   with_customer_ssh_the_hop_rule_comes_before_the_private_drop
# HF6 a released hop site is expected back without its rule
qk '        crate::site::spec_firewall(spec)' \
   '        crate::site::desired_firewall(&spec.fw_group, spec.ssh_port) // knife' \
   a_released_hop_site_is_expected_back_with_its_hop_rule
