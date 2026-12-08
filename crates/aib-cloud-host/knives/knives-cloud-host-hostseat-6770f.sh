#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# HS1-HS17 (6770f 12-06, PLAN-host-seat-readonly-and-site-ssh-6770f-1206 r1 甲; THREAT-host-seat-on-server-c2f0b-1206): every check of
# `aib-cloud-host host-seat` (the read-only host seat's forced command) is bitten by its own test.
# Each knife must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
hs() { python3 -I scripts/knife.py crates/aib-cloud-host/src/hostseat.rs "$1" "$2" \
         --expect-fail "hostseat::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "hostseat::tests::$3"; }
# HS1 a request outside the table runs site verify
hs '        _ => Err("refused"),' '        _ => Ok(Action::Status),' the_table_is_closed
# HS2 a CT no record names is taken
hs 'if cts.contains(&ct) {' 'if true || cts.contains(&ct) {' a_ct_or_site_no_record_names_is_refused
# HS3 a site code no record has is taken
hs 'if codes.iter().any(|c| c == code) {' 'if true || codes.iter().any(|c| c == code) {' a_ct_or_site_no_record_names_is_refused
# HS4 a site code of any shape is looked up
hs 'if !aib_cloud::site::valid_code(code) {' 'if false && !aib_cloud::site::valid_code(code) {' a_ct_or_site_no_record_names_is_refused
# HS5 control characters and non-ASCII are taken
hs "if !r.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {" "if false && !r.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {" \
   odd_bytes_or_a_long_request_are_refused
# HS6 it runs when not root
hs 'if euid != 0 {' 'if false && euid != 0 {' only_the_seat_through_its_sudo_line_gets_in
# HS7 any account through sudo is the seat (SUDO_UID not checked)
hs '|| sudo_uid != Some(seat.to_string().as_str())' '|| (false && sudo_uid != Some(seat.to_string().as_str()))' \
   only_the_seat_through_its_sudo_line_gets_in
# HS8 any sudo command line is taken
hs 'if sudo_command != Some(SUDO_LINE) {' 'if false && sudo_command != Some(SUDO_LINE) {' only_the_seat_through_its_sudo_line_gets_in
# HS9 addresses and domain names reach the seat
hs 's.push_str(&crate::worker_err::mask(&l));' 's.push_str(&l);' output_is_masked_and_capped
# HS10 output is not cut at 64 KB
hs 'if s.len() > OUT_MAX {' 'if false && s.len() > OUT_MAX {' output_is_masked_and_capped
# HS11 the host's own names reach the seat
hs 'let (l, _) = hide.hide(&l);' 'let (l, _) = (l.clone(), hide.words().len());' output_is_masked_and_capped
# HS12 a record's code of any shape is kept
hs 'if aib_cloud::site::valid_code(code) {' 'if true || aib_cloud::site::valid_code(code) {' records_give_cts_and_codes
# HS13 the off switch is ignored (c2f0b M1)
hs '    fs::symlink_metadata(path).is_ok()' '    false && fs::symlink_metadata(path).is_ok()' the_off_switch_is_anything_at_its_path
# HS14 a dangling link at the off switch's path does not turn it off
hs '    fs::symlink_metadata(path).is_ok()' '    fs::metadata(path).is_ok()' the_off_switch_is_anything_at_its_path
# HS15 an e-mail address keeps its local part (f163c L1)
hs '        if is_email {' '        if false && is_email {' emails_and_query_strings_are_masked_whole
# HS16 a query string's values reach the seat (f163c L1)
hs "        if let Some(q) = p.find('?') {" "        if let Some(q) = p.find('\\u{0}') {" emails_and_query_strings_are_masked_whole
# HS17 the output skips the e-mail / query mask
hs '        let l = mask_email_query(&l);' '        let l = if l.is_empty() { mask_email_query(&l) } else { l };' emails_and_query_strings_are_masked_whole
echo "knives-cloud-host-hostseat-6770f: all 17 bit"
