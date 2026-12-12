#!/usr/bin/env bash
# aib-knives: os=any
# EZ1–EZ12 (c2f0b 11-30, IFACE-ez2-host-card-aibd-c2f0b-1130;Andy 14:5x「先給我一個測試碼」):
# a test code is taken only when it is a user certificate for this machine's Ez2 key, one known
# principal, a serial code, unexpired, and only with the owner's fingerprint; the card carries no
# address; only three read-only actions reach the host's gate. Each knife breaks one rule and
# turns its test red. Run from the repo root.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
# knife-anchors reads only $1..$9 of a function: one wrapper per file; $5 is --lib or the test file
ez() { python3 -I scripts/knife.py "crates/aibd/src/$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked $5 "$4"; }
# EZ1 a certificate for another machine's key is taken
ez ez2_host.rs '            if keys.shared.as_deref().and_then(key_of) != Some(c.key) {' \
  '            if keys.shared.as_deref().and_then(key_of).is_none() { // knife' \
  ez2_host::tests::only_this_machines_unexpired_new_code_is_taken --lib
# EZ2 an expired certificate is taken
ez ez2_host.rs '    if c.valid_before <= now {' \
  '    if c.valid_before < now.saturating_sub(1 << 40) { // knife' \
  ez2_host::tests::only_this_machines_unexpired_new_code_is_taken --lib
# EZ3 the card carries a host field
ez ez2_host.rs '        "kind": "ez2",' \
  '        "kind": "ez2", "hostkey": "x", // knife' \
  ez2_host::tests::the_card_carries_no_address_account_or_host_key --lib
# EZ4 an action other than the three reaches the gate
# (08de5 11-30 0b: the actions are a table; an unknown name now takes a row's place)
ez ez2_host.rs '        .find(|a| a.name == action_name)' \
  '        .find(|a| a.name == action_name || a.arg == Arg::None) // knife' \
  ez2_host::tests::only_the_three_read_only_actions_reach_the_gate --lib
# EZ5 a container code of another shape reaches the gate
ez ez2_host.rs "            .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b))" \
  "            .all(|b| b != b' ') // knife" \
  ez2_host::tests::only_the_three_read_only_actions_reach_the_gate --lib
# EZ6 what the host printed goes back outside the gate's alphabet
ez ez2_host.rs "                    c.is_ascii_lowercase()" \
  "                    !c.is_control() // knife" \
  ez2_host::tests::only_the_three_read_only_actions_reach_the_gate --lib
# EZ7 an endpoint file with a line the reader does not take (addr named twice, user, proxycommand) is read
ez ez2_host.rs $'            _ => return None,\n        }\n    }\n    Some(Endpoint {' \
  $'            _ => continue, // knife\n        }\n    }\n    Some(Endpoint {' \
  ez2_host::tests::the_host_comes_only_from_the_sheets_endpoint_file --lib
# EZ8 a principal with a role the host does not know is taken
ez ez2_host.rs '                && ROLES.contains(r) =>' \
  '                && (ROLES.contains(r) || !r.is_empty()) => // knife' \
  ez2_host::tests::a_test_code_is_read_from_the_certificate_itself --lib
# EZ9 a certificate with more than one principal is taken
ez ez2_host.rs '    if !ps.0.is_empty() {' \
  '    if ps.0.len() > 1 << 20 { // knife' \
  ez2_host::tests::a_test_code_is_read_from_the_certificate_itself --lib
# EZ10 a host certificate is taken as a user one
ez ez2_host.rs '    if r.take(4).ok_or_else(shape)? != 1u32.to_be_bytes() {' \
  '    if r.take(4).ok_or_else(shape)?.is_empty() { // knife' \
  ez2_host::tests::a_test_code_is_read_from_the_certificate_itself --lib
# EZ11 ssh is not given the card's certificate
ez ez2_host.rs '        ["-o".into(), format!("CertificateFile={cert}"), "-T".into()],' \
  '        ["-o".into(), format!("IdentityFile={cert}"), "-T".into()], // knife' \
  ez2_host::tests::the_host_comes_only_from_the_sheets_endpoint_file --lib
# EZ12 a test code is kept without the owner's fingerprint
ez ez2_host.rs '    let Some(ticket) = req.ticket else {' \
  '    let Some(ticket) = req.ticket.or(Some(String::new())) else { // knife' \
  a_test_code_becomes_a_card_only_with_the_owners_fingerprint '--test ez2_host_page'
# EZT1 (3e53b REVIEW-fc7f9-ez2fix-vertip L1) a type word broken by the paste's fold is not joined back
ez ez2_host.rs '    while head.len() < TYPE.len() {' \
  '    while head.is_empty() { // knife' \
  ez2_host::tests::a_test_code_is_read_from_the_certificate_itself --lib
# EZT2 (same) the joined first words are taken without being exactly the type
ez ez2_host.rs '    if head != TYPE {' \
  '    if !head.starts_with(TYPE) { // knife' \
  ez2_host::tests::a_test_code_is_read_from_the_certificate_itself --lib
