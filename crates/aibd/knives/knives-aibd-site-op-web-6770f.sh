#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knives: job=rust
# SW1-SW9 (6770f 12-01; G3 act wiring, CONTRACT-acmetrade-site-ops-216d5-1201): the gate's operation answer read
# strictly, a plan asked only for its own target shape, and the owner's window signing the gate's bytes only with a
# key that signs. Each knife, put in, must turn its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sw() { python3 -I scripts/knife.py crates/aibd/src/site_op_web.rs "$1" "$2" --expect-fail "site_op_web::tests::$3" \
         -- cargo test -p aibd --locked --lib "site_op_web::tests::$3"; }
ok() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "owner_ok::$3" \
         -- cargo test -p aibd --locked --lib "owner_ok::$3"; }
okw() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "site_op_web::tests::$3" \
         -- cargo test -p aibd --locked --lib "site_op_web::tests::$3"; }
# SW1 any state word taken
sw '    (op_id_ok(op) && STATES.contains(&state)).then(|| (op.to_owned(), state.to_owned()))' \
   '    (op_id_ok(op) && !state.is_empty()).then(|| (op.to_owned(), state.to_owned())) // knife' \
   the_gate_s_operation_line_is_read_strictly
# SW2 an operation id in upper case taken
sw '            .all(|c| c.is_ascii_digit() || (b'"'"'a'"'"'..=b'"'"'f'"'"').contains(c))' \
   '            .all(u8::is_ascii_hexdigit) // knife' \
   the_gate_s_operation_line_is_read_strictly
# SW3 an archive plan asked for any word
# (anchor: the Archive | Remove | Golive arm's own line since golive joined it)
sw '            site_op_sign::site_code_ok(target) && www.is_none()' \
   '            !target.contains('"'"' '"'"') && www.is_none() // knife' \
   a_plan_command_takes_only_its_own_target_shape
# SW4 the window signs the ticket's binding, not the gate's bytes
ok '        let msg = signed.unwrap_or_else(|| binding(&ticket, ask));' \
   '        let msg = signed.map_or_else(|| binding(&ticket, ask), |_| binding(&ticket, ask)); // knife' \
   dry_tests::a_signing_ask_signs_the_given_bytes_once
# SW5 a gesture-only check raises the window anyway
ok '            return Asked::Unavailable("owner_key_needed");' \
   '            return self.ask_inner(ask, None, Some(msg), spawn); // knife' \
   dry_tests::a_signing_ask_signs_the_given_bytes_once
# SW6 a status word not agreed is passed on (f163c REVIEW-jng3 M3)
sw '            _ => return None,' \
   '            _ => {} // knife' \
   the_status_answer_carries_only_the_agreed_result_words
# SW7 a status word given twice is taken
sw '        if seen.contains(&k) || v.is_empty() || v.len() > 160 {' \
   '        if v.is_empty() || v.len() > 160 { // knife' \
   the_status_answer_carries_only_the_agreed_result_words
# SW8 the key signs any text for the site operation (f163c REVIEW-jng3 N1)
okw '    operation == crate::site_op_web::OP && msg.starts_with(b"ez2-site-op-v1\n")' \
   '    operation == crate::site_op_web::OP || msg.starts_with(b"ez2-site-op-v1\n") // knife' \
   the_key_signs_only_the_site_operation_s_text
# SW9 one proof too many kept (f163c REVIEW-jng3 N3)
sw '    for (_, path) in mine.into_iter().skip(keep) {' \
   '    for (_, path) in mine.into_iter().skip(keep + 1) { // knife' \
   only_the_newest_proofs_are_kept_and_nothing_else_is_touched
# SW10-12 the page's act body (it carries its type) refused again (Andy 12-02 03:11 ez2_body; f163c REVIEW-siteop-type)
sw '    #[serde(rename = "type")] // the act'"'"'s type: plan' \
   '    #[serde(rename = "kind")] // knife' \
   the_page_s_bodies_with_their_type_are_read
sw '    #[serde(rename = "type")] // the act'"'"'s type: apply' \
   '    #[serde(rename = "kind")] // knife' \
   the_page_s_bodies_with_their_type_are_read
sw '    #[serde(rename = "type")] // the act'"'"'s type: status' \
   '    #[serde(rename = "kind")] // knife' \
   the_page_s_bodies_with_their_type_are_read
