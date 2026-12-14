#!/usr/bin/env bash
# aib-knives: os=any
# SR1–SR20 (6770f 11-28, IFACE-site-first-6770f-1128 r1 §二; 3e53b 22:1x pre-read M1 / L1–L3): act
# site_first_register reads the receipt and the server row again each call, binds the whole window (the
# container's fingerprint beside the note that an AI can change the file, the server row, the site, the
# sheet and its SHA-256, the checks as the receipt's words) and writes one test_container row through that
# server with the constant jump user. Nothing connects. Each knife breaks one rule and turns its test red.
# Run from the repo root.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
# knife-anchors reads only $1..$9 of a function: one wrapper per file
sr() { python3 -I scripts/knife.py "crates/aibd/src/$1.rs" "$2" "$3" --expect-fail "$1::tests::$4" \
  -- cargo test -p aibd --locked --lib "$1::tests::$4"; }
# SR1 the window drops the note that an AI can change the receipt (3e53b M1)
sr site_register '        "key_note": sr::KEY_NOTE,' '        "key_note": sr::CHECKS_NOTE, // knife' the_window_holds_everything_the_owner_compares
# SR2 the ticket does not bind the server row's host key
sr site_register '        "via_fingerprint": fp(&via.hostkey),' '        "via_fingerprint": fp(&r.container.hostkey), // knife' the_window_holds_everything_the_owner_compares
# SR3 the ticket does not bind the sheet's SHA-256
sr site_register '        "sign_sha256": r.sign_sha256,' '        "sign_sha256": r.sign_sha256.len(), // knife' the_window_holds_everything_the_owner_compares
# SR4 the row is written as a server
sr site_register '        kind: sr::CONTAINER.into(),' '        kind: crate::managed_server::KIND.into(), // knife' the_row_is_a_site_container_through_its_server
# SR5 the jump user is read from the receipt (3e53b L2: a constant)
sr site_register '        hop_user: Some(sr::HOP_USER.into()),' '        hop_user: Some(r.container.name.clone()), // knife' the_row_is_a_site_container_through_its_server
# SR6 this computer's addresses are not checked
sr site_register '    let via = sr::against(&r, rows, own)?.clone();' '    let via = sr::against(&r, rows, &own[..0])?.clone(); // knife' the_receipt_and_the_row_are_read_again_each_call
# SR7 a container already registered is asked again
sr site_register '    if sr::registered(&r, &via, rows) {' '    if sr::registered(&r, &via, rows) && false { // knife' the_receipt_and_the_row_are_read_again_each_call
# SR8 a name already listed is asked
sr site_register '    if rows.iter().any(|h| h.name == name) {' '    if rows.iter().any(|h| h.name == name) && false { // knife' the_receipt_and_the_row_are_read_again_each_call
# SR9 a missing receipt says something else
sr site_register '        return Err("site_receipt_missing");' '        return Err("unreadable"); // knife' the_receipt_and_the_row_are_read_again_each_call
# SR10 a domain out of shape is not site_domain_refused
sr site_register '        "domain" => (StatusCode::BAD_REQUEST, "site_domain_refused", None),' '        "domain" => (StatusCode::BAD_REQUEST, "site_receipt_bad", Some("domain")), // knife' each_refusal_has_its_code
# SR11 the system window's sentence drops the note that an AI can change the receipt (owner_ok)
sr owner_ok '                crate::site_receipt::KEY_NOTE,' '                crate::site_receipt::CHECKS_NOTE, // knife' the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# SR12 a check the receipt says false still gets a sentence (3e53b L1)
sr owner_ok '                || v["hop_user"] != crate::site_receipt::HOP_USER' '                && v["hop_user"] != crate::site_receipt::HOP_USER // knife' the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# SR13 (3e53b 2cb1 N1) the window drops that the site's address comes from the receipt
sr site_register '        "site_note": SITE_NOTE,' '        "site_note": DOES, // knife' the_window_holds_everything_the_owner_compares
# SR14 the system window's sentence drops it too
sr owner_ok '                crate::site_register::SITE_NOTE,' '                crate::site_register::DOES, // knife' the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# SR15 (3e53b 382fd L1) a code that is not one names a file outside the receipts' folder
sr site_register '    if !sr::code_ok(code) {' '    if !sr::code_ok(code) && false { // knife' the_receipt_and_the_row_are_read_again_each_call
# SR16 (3e53b 382fd N1) a name aibd's test machine list holds is not taken
sr site_register '    if crate::trusted_hosts::load(&list).is_ok_and(|(l, _)| l.iter().any(|x| x.name == name)) {' '    if crate::trusted_hosts::load(&list).is_ok_and(|(l, _)| l.iter().any(|x| x.name == name) && false) { // knife' the_receipt_and_the_row_are_read_again_each_call
# SR17 (3e53b 22:58) the row is named the container's code, not aibtest-<code>
sr site_register '        name: sr::row_name(r),' '        name: r.code.clone(), // knife' the_row_is_a_site_container_through_its_server
# SR18 (3e53b 22:58) the window drops the tenant
sr site_register '        "tenant": r.tenant,' '        "tenant": r.code, // knife' the_window_holds_everything_the_owner_compares
# SR19 (3e53b 22:58) a window for another tenant still gets the plain sentence
sr owner_ok '                || v["tenant"] != crate::site_receipt::TENANT' '                || v["tenant"].is_null() // knife' the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# SR20 (5b560 12-11) a site's container is registered again (red on site_register_open)
sr site_register '    closed()' '    register_when_open(st, body, by).await // knife' no_site_container_is_registered
echo "site_register knives: 20/20 bite"
