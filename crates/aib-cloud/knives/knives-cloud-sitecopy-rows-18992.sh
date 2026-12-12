#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# Knife names SCR1–SCR5 (were R1–R5; renamed 12-12: taken by knives-reissue-c2f0b). SR (18992 12-11, site copy slice 2): aib-cloud::sitecopy::rows reads read.php's answer strictly.
# Each knife must turn its own test red; every mutant keeps the names it replaces in use, so it
# builds under -D warnings. Run from the repo root.
set -eo pipefail
set -eu
c() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud --locked --lib "$4"; }
# SCR1 a table's count that does not add up passes
c crates/aib-cloud/src/sitecopy/rows.rs '        if n.as_u64() != seen.map(|s| s as u64) {' '        if n.as_u64() != seen.map(|s| s as u64) && false { // knife' \
  a_count_that_does_not_add_up_stops
# SCR2 a table not on the list is read as one
c crates/aib-cloud/src/sitecopy/rows.rs '    if !known(list, t) {' '    if !known(list, t) && false { // knife' \
  a_table_not_on_the_list_stops
# SCR3 a shape line of another shape passes
c crates/aib-cloud/src/sitecopy/rows.rs '            if t == SHAPE && (r.len() != 2 || !r.contains_key("name") || !r.contains_key("sql")) {' '            if t == SHAPE && (r.len() != 2 || !r.contains_key("name") || !r.contains_key("sql")) && false { // knife' \
  a_row_of_another_shape_stops
# SCR4 a left name is kept as the site wrote it
c crates/aib-cloud/src/sitecopy/rows.rs '        let name = names::row_name(b64_text(l)?.expose());' '        let raw = b64_text(l)?; let name = if raw.expose().is_empty() { names::row_name(raw.expose()) } else { String::from_utf8_lossy(raw.expose()).into_owned() }; // knife' \
  a_left_name_is_shown_only_as_a_name_may_be
# SCR5 a place holds the base64, not the value
c crates/aib-cloud/src/sitecopy/rows.rs '                    place.extend_from_slice(b64_text(x)?.expose());' '                    place.extend_from_slice(x.as_str().unwrap_or_default().as_bytes()); // knife' \
  the_places_are_each_columns_values_opened

echo "sitecopy rows knives: 5/5 bite"
