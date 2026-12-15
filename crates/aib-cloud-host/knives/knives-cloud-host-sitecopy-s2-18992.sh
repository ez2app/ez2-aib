#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# Knife names SCH1–SCH25 (were H1–H25; renamed 12-12: H2, H7 taken elsewhere). SC2 (18992 12-11, site copy slice 2, PLAN-sitecopy-s2 r1 + afb95 C1-C7): `site copy-main --plan`
# reads the main site once, checks both sites, the trial and the room, and prints only the plan.
# Each knife must turn its own test red; every mutant keeps the names it replaces in use, so it
# builds under -D warnings. Run from the repo root.
set -eo pipefail
set -eu
h() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# SCH1 the trial query need not answer 1
h crates/aib-cloud-host/src/sitecopycmd.rs '    if q.0 != b"1\n" {' '    if q.0 != b"1\n" && false { // knife' \
  the_test_sites_client_and_trial_must_hold_before_a_plan_is_written
# SCH2 an empty trial export passes
h crates/aib-cloud-host/src/sitecopycmd.rs '    if bytes == 0 {' '    if bytes == 0 && false { // knife' \
  the_test_sites_client_and_trial_must_hold_before_a_plan_is_written
# SCH3 no database client is no stop
h crates/aib-cloud-host/src/sitecopycmd.rs '        .map_err(|()| check("no_db_client"))?;' '        .ok(); // knife: the missing client is dropped' \
  the_test_sites_client_and_trial_must_hold_before_a_plan_is_written
# SCH4 what a step printed shows in Debug
h crates/aib-cloud-host/src/sitecopycmd.rs '        write!(f, "Ran({} bytes)", self.0.len())' '        write!(f, "Ran({} bytes {})", self.0.len(), String::from_utf8_lossy(&self.0)) // knife' \
  no_value_of_a_site_is_ever_printed
# SCH5 the main site is read a second time
h crates/aib-cloud-host/src/sitecopycmd.rs '    php_said(&read_out.0)?;' '    php_said(&read_out.0)?; let _again = host.run(&main, Step::Php(Part::Read), list_text.as_bytes(), plan::MAX_ROWS_BYTES); // knife' \
  the_main_site_is_read_once_and_the_test_site_only_looked_at
# SCH6 tar follows links to what they point at
h crates/aib-cloud-host/src/sitecopycmd.rs '                "--hard-dereference",' '                "--dereference", // knife' \
  a_link_in_the_archive_stops
# SCH7 tar walks folders it is given
h crates/aib-cloud-host/src/sitecopycmd.rs '                "--no-recursion",' '                "--recursion", // knife' \
  every_step_runs_as_the_site_in_its_container
# SCH8 the PHP loads WordPress (its plugins, must-load plugins, drop-ins)
h crates/aib-cloud-host/src/sitecopycmd.rs '            wp(&["eval", code.as_str(), "--skip-wordpress"])' '            wp(&["eval", code.as_str()]) // knife' \
  every_step_runs_as_the_site_in_its_container
# SCH9 what the archive holds is not checked against what was picked
h crates/aib-cloud-host/src/sitecopycmd.rs '    let files_bytes = tar::check(&archive.0, &picked.go).map_err(check)?;' '    let files_bytes = tar::check(&archive.0, &picked.go).unwrap_or(archive.0.len() as u64); // knife' \
  a_link_in_the_archive_stops
# SCH10 a guarded test site is copied over
h crates/aib-cloud-host/src/sitecopycmd.rs '        Some(true) => return Err(check("test_guard_on")),' '        Some(true) => {} // knife' \
  each_site_check_stops_with_its_word
# SCH11 a stage site is taken as the main site
h crates/aib-cloud-host/src/sitecopycmd.rs '    if host.marker(&main.code).is_some() {' '    if host.marker(&main.code).is_some() && false { // knife' \
  each_site_check_stops_with_its_word
# SCH12 a site that is not live is used
h crates/aib-cloud-host/src/sitecopycmd.rs '    if c.mark != crate::gate::Mark::Live {' '    if c.mark != crate::gate::Mark::Live && false { // knife' \
  each_site_check_stops_with_its_word
# SCH13 the acceptance plugin on the test site is passed over
h crates/aib-cloud-host/src/sitecopycmd.rs '    if test.accept {' '    if test.accept && false { // knife' \
  what_each_site_says_it_is_must_hold
# SCH14 people on the test site are passed over
h crates/aib-cloud-host/src/sitecopycmd.rs '    if test.users.saturating_sub(test.admins) != 0 || on != 0 || test.shop != 0 {' '    if (test.users.saturating_sub(test.admins) != 0 && false) || on != 0 || test.shop != 0 { // knife' \
  what_each_site_says_it_is_must_hold
# SCH15 another table prefix counts as the same WordPress
h crates/aib-cloud-host/src/sitecopycmd.rs '            != (&test.core, &test.prefix, &test.db_version)' '            != (&test.core, &main.prefix, &test.db_version) // knife' \
  what_each_site_says_it_is_must_hold
# SCH16 a site that names no core counts as the same WordPress
h crates/aib-cloud-host/src/sitecopycmd.rs '    if main.core.is_empty()' '    if (main.core.is_empty() && false) // knife' \
  what_each_site_says_it_is_must_hold
# SCH17 a site at another address is used
h crates/aib-cloud-host/src/sitecopycmd.rs '    if !at(main, m) || !at(test, t) {' '    if (!at(main, m) || !at(test, t)) && false { // knife' \
  what_each_site_says_it_is_must_hold
# SCH18 memory is not counted in the room
h crates/aib-cloud-host/src/sitecopycmd.rs '    if ct_free < 3 * size + GIB || room.host < 2 * size + 4 * GIB || room.mem < 5 * size + 2 * GIB {' '    if ct_free < 3 * size + GIB || room.host < 2 * size + 4 * GIB || (room.mem < 5 * size + 2 * GIB && false) { // knife' \
  too_little_room_stops
# SCH19 one known key in what would go is let through
h crates/aib-cloud-host/src/sitecopycmd.rs '    if !keys::hits(&known, &look).is_empty() {' '    if keys::hits(&known, &look).len() > 1 { // knife' \
  a_known_key_in_what_would_go_stops
# SCH20 the files are not searched for keys
h crates/aib-cloud-host/src/sitecopycmd.rs '    look.push(("files", &archive.0));' '    look.push(("files", &archive.0[..0])); // knife' \
  a_known_key_in_what_would_go_stops
# SCH21 every PHP stop word is the same word
h crates/aib-cloud-host/src/sitecopycmd.rs '                .find(|(said, _)| said.as_bytes() == w)' '                .find(|(said, _)| said.as_bytes() == w && false) // knife' \
  the_php_words_are_its_own_or_none
# SCH22 a must-load plugin's extra line before the sums is read past
h crates/aib-cloud-host/src/sitecopycmd.rs "    let one_line = !body.contains(&b'\\n');" "    let one_line = !body.contains(&b'\\n') || true; // knife" \
  a_must_load_plugins_line_is_never_passed_over
# SCH23 a must-load plugin's extra line before what a site says it is is read past
h crates/aib-cloud-host/src/sitecopycmd.rs "    if body.contains(&b'\\n') {" "    if body.contains(&b'\\n') && false { // knife" \
  a_must_load_plugins_line_is_never_passed_over
# SCH24 a rows query without an order is let through
h crates/aib-cloud-host/src/sitecopy-read.php 'c_ids( $ids ) . " ORDER BY meta_id" )' 'c_ids( $ids ) . "" )' \
  every_rows_query_has_one_order
# SCH25 a wp-content that finds nothing (itself a link) makes a plan of no files
h crates/aib-cloud-host/src/sitecopycmd.rs '    if found.0.is_empty() {' '    if found.0.is_empty() && false { // knife' \
  a_wp_content_that_finds_nothing_is_not_read
echo "sitecopy s2 host knives: 25/25 bite"
