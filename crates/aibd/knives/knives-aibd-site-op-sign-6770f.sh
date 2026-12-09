#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knives: job=rust
# SO1-SO9 (6770f 12-01; G3 of FLOW-andywin-owner-key-c2f0b-1201, CONTRACT-acmetrade-site-ops-216d5-1201 line 20-21):
# aibd signs only the gate's own plan, read strictly, with the gate's byte layout, in a window whose words aibd
# makes, once, with a key that signs. Each knife, put in, must turn its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
so() { python3 -I scripts/knife.py crates/aibd/src/site_op_sign.rs "$1" "$2" --expect-fail "site_op_sign::tests::$3" \
         -- cargo test -p aibd --locked --lib "site_op_sign::tests::$3"; }
# SO1 a CR in the answer is read through
so "    if text.len() > 2048 || !text.ends_with('\n') || text.contains('\r') {" \
   "    if text.len() > 2048 || !text.ends_with('\n') { // knife" \
   a_plan_answer_off_in_any_way_is_refused
# SO2 plan_sha256 not tied to plan_id
so '        || v(1) != v(0)' \
   '        || v(1).is_empty() // knife' \
   a_plan_answer_off_in_any_way_is_refused
# SO3 the gate's layout: nonce and plan id swapped
so '        p.plan_id,' \
   '        p.nonce, // knife' \
   payload_is_the_gate_s_test_vector
# SO4 a plan the page did not confirm is signed
so '    if confirmed_sha != p.plan_id {' \
   '    if confirmed_sha.is_empty() { // knife' \
   no_window_for_a_changed_expired_or_unsignable_plan
# SO5 an expired plan is signed
so '    if now >= p.expires_at || p.expires_at - now > MAX_VALIDITY {' \
   '    if now > p.expires_at + 600 { // knife' \
   no_window_for_a_changed_expired_or_unsignable_plan
# SO6 a gesture with no key counts
so '    if !presence.signs() {' \
   '    if !presence.signs() && false { // knife' \
   no_window_for_a_changed_expired_or_unsignable_plan
# SO7 a signature the key does not vouch for goes out
so '    if der.is_empty() || !presence.verify(payload(p).as_bytes(), &der) {' \
   '    if der.is_empty() { // knife' \
   no_window_for_a_changed_expired_or_unsignable_plan
# SO8 a kept plan can be signed twice
so '        let p = m.remove(&(host_id.to_owned(), plan_id.to_owned()))?;' \
   '        let p = m.get_mut(&(host_id.to_owned(), plan_id.to_owned())).map(|p| p.clone())?; // knife' \
   a_kept_plan_is_taken_once_and_only_by_its_card
# SO9 a create plan's DNS lines dropped (f163c REVIEW-jng3 M2)
so '            (None, None, Some(d))' \
   '            (None, None, Some(d).filter(|_| false)) // knife' \
   a_create_plan_may_carry_the_four_dns_lines_in_order
