#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# WE1-WE8 (6770f 12-03, ebab8 13:43; 3e53b / c2f0b L on d94da20ad8): the site-op worker's stderr goes to results/<op>.err,
# made new, 0600, only in root's own folder; cut to 8 KiB and masked at the end. Each knife must turn its test red.
# Run from the repo root.
set -euo pipefail
we() { python3 -I scripts/knife.py crates/aib-cloud-host/src/worker_err.rs "$1" "$2" \
         --expect-fail "worker_err::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "worker_err::tests::$3"; }
# WE1 a results folder others can write is taken
we '        .is_ok_and(|m| m.file_type().is_dir() && m.uid() == root_uid && m.mode() & 0o022 == 0)' \
   '        .is_ok_and(|m| m.file_type().is_dir() && m.uid() == root_uid) // knife' the_err_file_is_made_new_root_only_and_only_in_roots_own_folder
# WE2 a file already there is opened again (a second run writes into the first one's)
we '        .create_new(true)' \
   '        .create(true) // knife' the_err_file_is_made_new_root_only_and_only_in_roots_own_folder
# WE3 not cut to the cap (what was read past it kept)
we '    bytes.truncate(usize::try_from(ERR_MAX).unwrap_or(usize::MAX));' \
   '    bytes.truncate(usize::try_from(ERR_MAX + 1).unwrap_or(usize::MAX)); // knife' the_err_file_is_cut_masked_and_an_empty_one_removed
# WE4 domain names left in
we '    if is_domain(&h.to_ascii_lowercase()) {' \
   '    if false && is_domain(&h.to_ascii_lowercase()) { // knife' masking_takes_addresses_and_names_and_leaves_the_rest
# WE5 addresses left in
we '    if is_v4(h) {' \
   '    if false && is_v4(h) { // knife' masking_takes_addresses_and_names_and_leaves_the_rest
# WE6 any name taken, not only an operation id
we '    if !crate::site_operation_dispatch::op_id_ok(op) || !folder_ok(results, root_uid) {' \
   '    if !folder_ok(results, root_uid) { // knife' the_err_file_is_made_new_root_only_and_only_in_roots_own_folder
# WE7 (3e53b / c2f0b L1) a user's domain left in (@ not a cut)
we "        '\"', '\\'', '(', ')', ',', ';', '<', '>', '[', ']', '{', '}', '=', '@'," \
   "        '\"', '\\'', '(', ')', ',', ';', '<', '>', '[', ']', '{', '}', '=', // knife" masking_takes_addresses_and_names_and_leaves_the_rest
# WE8 (c2f0b N1) a time of day taken for an IPv6 address
we '        && (w.contains("::") || colons >= 7 || w.bytes().any(|b| b.is_ascii_alphabetic()))' \
   '        && (w.contains("::") || colons >= 2 || w.bytes().any(|b| b.is_ascii_alphabetic())) // knife' masking_takes_addresses_and_names_and_leaves_the_rest
