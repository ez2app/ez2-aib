#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# SP1-SP10 (18992 12-10, customer ssh P2a-2, P2a-0 r1 §3 / r2 §B): what sshd -T prints for a jump account and for
# the host is read key by key (missing, doubled or another value differs; never "the first one counts"); the expected
# settings are the jump block's own; only OpenSSH 9.1 or later, named exactly once, takes an expiry-time ending in Z.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sp() { python3 -I scripts/knife.py crates/aib-cloud/src/sshkey.rs "$1" "$2" --expect-fail "sshkey::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "sshkey::tests::$3"; }
# SP1 another value passes
sp '            [one] if *one == want => continue,' \
   '            [one] if *one == want || !one.is_empty() => continue, // knife' \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP2 a doubled key counts by its first value
sp '            many => Some(many.join(" | ")),' \
   '            [first, ..] if *first == want => continue, many => Some(many.join(" | ")), // knife' \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP3 a missing key passes
sp '            [] => None,' \
   '            [] => continue, // knife' \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP4 a key printed in another case is another key
sp '            if k.eq_ignore_ascii_case(key) {' \
   '            if k == key { // knife' \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP5 a trailing blank is part of the value
sp "            let line = line.trim_end_matches([' ', '\\t']);" \
   "            let line = line.trim_end_matches(['\\t']); // knife" \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP6 OpenSSH 9.0 takes an expiry ending in Z
sp '    (major, minor) >= (9, 1)' \
   '    (major, minor) >= (9, 0) // knife' \
   only_openssh_9_1_or_later_takes_an_expiry_ending_in_z
# SP7 of two versions in one text the first counts
sp '    let (Some((at, _)), None) = (found.next(), found.next()) else {' \
   '    let (Some((at, _)), _) = (found.next(), found.next()) else { // knife' \
   only_openssh_9_1_or_later_takes_an_expiry_ending_in_z
# SP8 a version number of four digits is read
sp '        if n == 0 || n > 3 {' \
   '        if n == 0 || n > 4 { // knife' \
   only_openssh_9_1_or_later_takes_an_expiry_ending_in_z
# SP9 the expected settings drift from the jump block
sp '        ("permitlisten", "none"),' \
   '        ("permitlisten", "any"), // knife' \
   the_jump_expectation_is_the_dropin_word_for_word
# SP10 the host is not checked for a user CA
sp 'pub const GLOBAL_EXPECT: &[(&str, &str)] = &[("trustedusercakeys", "none")];' \
   'pub const GLOBAL_EXPECT: &[(&str, &str)] = &[]; // knife' \
   the_jump_expectation_is_the_dropin_word_for_word
