#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# aib-cloud sitecopy (DESIGN-ez2pm-site-copy-rust-18992-1211 r2, slice 1a): each knife breaks one rule of the copy's
# key search or of what may be shown, and its own test must go red. COPY r7's knives-r7 (aeb5c's, afb95's, 18992's)
# moved here; the ninth ("an EXEMPT place of any signs") has no Rust form: the place is the list's own path after the
# row's name, both read strictly (list.rs, names.rs). Run from the repo root.
set -eo pipefail
set -eu
ck() { python3 -I scripts/knife.py "crates/aib-cloud/src/sitecopy/$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aib-cloud --locked --lib "sitecopy::$5::tests::$4"; }
# aeb5c (knives-r7): the option's name alone, not its path, is exempted
ck keys.rs '                .any(|x| x.option.as_bytes() == name && x.path == path)' \
   '                .any(|x| x.option.as_bytes() == name && (x.path == path || true)) // knife' \
   another_field_of_the_marked_option_with_a_value_like_it_still_a_key keys
# aeb5c (knives-r7): the exemption list taken away
ck keys.rs '        kind == Kind::Option' \
   '        kind == Kind::Option && false // knife' \
   the_marked_place_scheme_values_are_not_keys keys
# 18992 (knives-r7): the path alone, any option
ck keys.rs '                .any(|x| x.option.as_bytes() == name && x.path == path)' \
   '                .any(|x| (x.option.as_bytes() == name || true) && x.path == path) // knife' \
   an_option_not_marked_the_same_shape_still_keys keys
# 18992 (knives-r7): the exempted value let through everywhere once a place was passed over
ck keys.rs '        if self.found.iter().any(|f| f.value == *v) {' \
   '        if self.found.iter().any(|f| f.value == *v) || !self.exempt.is_empty() { // knife' \
   the_value_is_not_let_through_found_elsewhere_it_is_a_key keys
# 18992 (knives-r7): a stored text at the marked place passed over
ck keys.rs '                        let plain = !looks_stored(s.expose()) && !starts_like_json(s.expose());' \
   '                        let plain = (!looks_stored(s.expose()) || true) && !starts_like_json(s.expose()); // knife' \
   a_stored_array_at_the_marked_place_is_walked_not_passed_over keys
# afb95 (knives-r7): no EXEMPT line
ck keys.rs '                                    .insert(format!("{} {p}", names::row_name(row.at)));' \
   '                                    .remove(&format!("{} {p}", names::row_name(row.at))); // knife' \
   the_marked_place_scheme_values_are_not_keys keys
# afb95 (knives-r7): the value shown in the EXEMPT line
ck keys.rs '                                    .insert(format!("{} {p}", names::row_name(row.at)));' \
   '                                    .insert(format!("{} {p} {}", names::row_name(row.at), alloc::string::String::from_utf8_lossy(s.expose()))); // knife' \
   each_one_passed_over_says_exempt_with_its_place_never_its_value keys
# afb95 (knives-r7, read_keys counted EXEMPT lines): a place passed over is walked as a key after all
ck keys.rs '                            continue;' \
   '                            let _ = 0; // knife' \
   the_marked_place_scheme_values_are_not_keys keys
# k_like: a bare web address taken for a key
ck keys.rs '        .strip_prefix(b"https://")' \
   '        .strip_prefix(b"https://knife")' \
   keys_found_by_name_and_shape keys
# the search must find every key where it came from (COPY r7 blind-search)
ck keys.rs '        if !needles(f.value.expose())' \
   '        if false && !needles(f.value.expose()) // knife' \
   a_search_that_does_not_find_a_key_where_it_came_from_stops keys
# fewer constants than the list says
ck keys.rs '    if constants < (list.constants_at_least as usize).max(1) {' \
   '    if false && constants < (list.constants_at_least as usize).max(1) { // knife' \
   fewer_keys_or_constants_than_the_list_says_stops keys
# the keys read in part (a row line lost)
ck keys.rs '                || n("rows") != Some(rows_seen as u64)' \
   '                || (n("rows") != Some(rows_seen as u64) && false) // knife' \
   the_keys_not_read_whole_stop keys
# a users field of 6 bytes or more not taken
ck keys.rs '                if s.len() >= 6 {' \
   '                if s.len() >= 60 { // knife' \
   users_fields_of_six_or_more_are_keys keys
# base64 in the key search: a value written in base64 is not looked for
ck keys.rs '        let a = &b[from..b.len() - cut];' \
   '        let a = &b[from..from + (b.len() - cut - from).min(7)]; // knife' \
   a_value_is_found_in_each_of_its_ways_of_writing keys
# a value's Debug shows the value
ck secret.rs '        write!(f, "Secret({} bytes)", self.0.len())' \
   '        write!(f, "Secret({} bytes {})", self.0.len(), alloc::string::String::from_utf8_lossy(&self.0)) // knife' \
   a_secret_shows_its_length_only secret
# base64 with left-over bits read
ck b64.rs '        if (pad == 1 && bytes[2] != 0) || (pad == 2 && (bytes[1] != 0 || bytes[2] != 0)) {' \
   '        if false && ((pad == 1 && bytes[2] != 0) || (pad == 2 && (bytes[1] != 0 || bytes[2] != 0))) { // knife' \
   base64_that_does_not_read_is_none b64
# the list read in part: an unknown key let by
ck list.rs '    if o.keys().any(|k| !KEYS.contains(&k.as_str())) {' \
   '    if o.keys().any(|k| !KEYS.contains(&k.as_str()) && k != "only" && k != "extra") { // knife' \
   a_list_is_never_read_in_part list
