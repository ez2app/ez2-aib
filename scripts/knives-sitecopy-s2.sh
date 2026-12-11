#!/usr/bin/env bash
# Site copy slice 2 knives (`aib-cloud-host site copy-main --plan` and `aib-cloud::sitecopy::rows`):
# each breaks one rule and must turn its own test red (scripts/knife.py checks the failed test's
# name). Every mutant keeps the names it replaces in use, so it builds under -D warnings.
# Run from the repo root.
set -eu
# FILE is written out on every line (not a variable): aib-xtask knife-anchors reads the anchors.
h() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
c() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud --locked --lib "$4"; }

# H1 the trial query need not answer 1
h crates/aib-cloud-host/src/sitecopycmd.rs '    if q.0 != b"1\n" {' '    if q.0 != b"1\n" && false { // knife' \
  the_test_sites_client_and_trial_must_hold_before_a_plan_is_written
# H2 an empty trial export passes
h crates/aib-cloud-host/src/sitecopycmd.rs '    if bytes == 0 {' '    if bytes == 0 && false { // knife' \
  the_test_sites_client_and_trial_must_hold_before_a_plan_is_written
# H3 no database client is no stop
h crates/aib-cloud-host/src/sitecopycmd.rs '        .map_err(|()| check("no_db_client"))?;' '        .ok(); // knife: the missing client is dropped' \
  the_test_sites_client_and_trial_must_hold_before_a_plan_is_written
# H4 what a step printed shows in Debug
h crates/aib-cloud-host/src/sitecopycmd.rs '        write!(f, "Ran({} bytes)", self.0.len())' '        write!(f, "Ran({} bytes {})", self.0.len(), String::from_utf8_lossy(&self.0)) // knife' \
  no_value_of_a_site_is_ever_printed
# H5 the main site is read a second time
h crates/aib-cloud-host/src/sitecopycmd.rs '    php_said(&read_out.0)?;' '    php_said(&read_out.0)?; let _again = host.run(&main, Step::Php(Part::Read), list_text.as_bytes(), plan::MAX_ROWS_BYTES); // knife' \
  the_main_site_is_read_once_and_the_test_site_only_looked_at
# H6 tar follows links to what they point at
h crates/aib-cloud-host/src/sitecopycmd.rs '                "--hard-dereference",' '                "--dereference", // knife' \
  a_link_in_the_archive_stops
# H7 tar walks folders it is given
h crates/aib-cloud-host/src/sitecopycmd.rs '                "--no-recursion",' '                "--recursion", // knife' \
  every_step_runs_as_the_site_in_its_container
# H8 the PHP loads WordPress (its plugins, must-load plugins, drop-ins)
h crates/aib-cloud-host/src/sitecopycmd.rs '            wp(&["eval", code.as_str(), "--skip-wordpress"])' '            wp(&["eval", code.as_str()]) // knife' \
  every_step_runs_as_the_site_in_its_container
# H9 what the archive holds is not checked against what was picked
h crates/aib-cloud-host/src/sitecopycmd.rs '    let files_bytes = tar::check(&archive.0, &picked.go).map_err(check)?;' '    let files_bytes = tar::check(&archive.0, &picked.go).unwrap_or(archive.0.len() as u64); // knife' \
  a_link_in_the_archive_stops
# H10 a guarded test site is copied over
h crates/aib-cloud-host/src/sitecopycmd.rs '        Some(true) => return Err(check("test_guard_on")),' '        Some(true) => {} // knife' \
  each_site_check_stops_with_its_word
# H11 a stage site is taken as the main site
h crates/aib-cloud-host/src/sitecopycmd.rs '    if host.marker(&main.code).is_some() {' '    if host.marker(&main.code).is_some() && false { // knife' \
  each_site_check_stops_with_its_word
# H12 a site that is not live is used
h crates/aib-cloud-host/src/sitecopycmd.rs '    if c.mark != crate::gate::Mark::Live {' '    if c.mark != crate::gate::Mark::Live && false { // knife' \
  each_site_check_stops_with_its_word
# H13 the acceptance plugin on the test site is passed over
h crates/aib-cloud-host/src/sitecopycmd.rs '    if test.accept {' '    if test.accept && false { // knife' \
  what_each_site_says_it_is_must_hold
# H14 people on the test site are passed over
h crates/aib-cloud-host/src/sitecopycmd.rs '    if test.users.saturating_sub(test.admins) != 0 || on != 0 || test.shop != 0 {' '    if (test.users.saturating_sub(test.admins) != 0 && false) || on != 0 || test.shop != 0 { // knife' \
  what_each_site_says_it_is_must_hold
# H15 another table prefix counts as the same WordPress
h crates/aib-cloud-host/src/sitecopycmd.rs '            != (&test.core, &test.prefix, &test.db_version)' '            != (&test.core, &main.prefix, &test.db_version) // knife' \
  what_each_site_says_it_is_must_hold
# H16 a site that names no core counts as the same WordPress
h crates/aib-cloud-host/src/sitecopycmd.rs '    if main.core.is_empty()' '    if (main.core.is_empty() && false) // knife' \
  what_each_site_says_it_is_must_hold
# H17 a site at another address is used
h crates/aib-cloud-host/src/sitecopycmd.rs '    if !at(main, m) || !at(test, t) {' '    if (!at(main, m) || !at(test, t)) && false { // knife' \
  what_each_site_says_it_is_must_hold
# H18 memory is not counted in the room
h crates/aib-cloud-host/src/sitecopycmd.rs '    if ct_free < 3 * size + GIB || room.host < 2 * size + 4 * GIB || room.mem < 5 * size + 2 * GIB {' '    if ct_free < 3 * size + GIB || room.host < 2 * size + 4 * GIB || (room.mem < 5 * size + 2 * GIB && false) { // knife' \
  too_little_room_stops
# H19 one known key in what would go is let through
h crates/aib-cloud-host/src/sitecopycmd.rs '    if !keys::hits(&known, &look).is_empty() {' '    if keys::hits(&known, &look).len() > 1 { // knife' \
  a_known_key_in_what_would_go_stops
# H20 the files are not searched for keys
h crates/aib-cloud-host/src/sitecopycmd.rs '    look.push(("files", &archive.0));' '    look.push(("files", &archive.0[..0])); // knife' \
  a_known_key_in_what_would_go_stops
# H21 every PHP stop word is the same word
h crates/aib-cloud-host/src/sitecopycmd.rs '                .find(|(said, _)| said.as_bytes() == w)' '                .find(|(said, _)| said.as_bytes() == w && false) // knife' \
  the_php_words_are_its_own_or_none
# H22 a must-load plugin's extra line before the sums is read past
h crates/aib-cloud-host/src/sitecopycmd.rs "    let one_line = !body.contains(&b'\\n');" "    let one_line = !body.contains(&b'\\n') || true; // knife" \
  a_must_load_plugins_line_is_never_passed_over
# H23 a must-load plugin's extra line before what a site says it is is read past
h crates/aib-cloud-host/src/sitecopycmd.rs "    if body.contains(&b'\\n') {" "    if body.contains(&b'\\n') && false { // knife" \
  a_must_load_plugins_line_is_never_passed_over
# H24 a rows query without an order is let through
h crates/aib-cloud-host/src/sitecopy-read.php 'c_ids( $ids ) . " ORDER BY meta_id" )' 'c_ids( $ids ) . "" )' \
  every_rows_query_has_one_order

# R1 a table's count that does not add up passes
c crates/aib-cloud/src/sitecopy/rows.rs '        if n.as_u64() != seen.map(|s| s as u64) {' '        if n.as_u64() != seen.map(|s| s as u64) && false { // knife' \
  a_count_that_does_not_add_up_stops
# R2 a table not on the list is read as one
c crates/aib-cloud/src/sitecopy/rows.rs '    if !known(list, t) {' '    if !known(list, t) && false { // knife' \
  a_table_not_on_the_list_stops
# R3 a shape line of another shape passes
c crates/aib-cloud/src/sitecopy/rows.rs '            if t == SHAPE && (r.len() != 2 || !r.contains_key("name") || !r.contains_key("sql")) {' '            if t == SHAPE && (r.len() != 2 || !r.contains_key("name") || !r.contains_key("sql")) && false { // knife' \
  a_row_of_another_shape_stops
# R4 a left name is kept as the site wrote it
c crates/aib-cloud/src/sitecopy/rows.rs '        let name = names::row_name(b64_text(l)?.expose());' '        let raw = b64_text(l)?; let name = if raw.expose().is_empty() { names::row_name(raw.expose()) } else { String::from_utf8_lossy(raw.expose()).into_owned() }; // knife' \
  a_left_name_is_shown_only_as_a_name_may_be
# R5 a place holds the base64, not the value
c crates/aib-cloud/src/sitecopy/rows.rs '                    place.extend_from_slice(b64_text(x)?.expose());' '                    place.extend_from_slice(x.as_str().unwrap_or_default().as_bytes()); // knife' \
  the_places_are_each_columns_values_opened
echo "sitecopy s2 knives: 29/29 bite"
