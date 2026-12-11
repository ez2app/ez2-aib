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
# ---- slice 1b: the attachments' files, pick, the archive, the plan
# termmeta's _wp_attached_file taken for a picture (tests5.py)
ck attach.rs '    for row in rows.iter().filter(|r| r.table == "postmeta") {' \
   '    for row in rows.iter().filter(|r| r.table == "postmeta" || true) { // knife' \
   sizes_php_could_not_open_stop attach
# sizes PHP could not open passed over instead of stopping
ck attach.rs '                Node::Text(_) => return Err("attachment_sizes_do_not_read"),' \
   '                Node::Text(_) => continue, // knife' \
   sizes_php_could_not_open_stop attach
# a size's name with a folder in it taken (../../wp-config.php)
ck attach.rs "                            if !f.contains(&b'/') {" \
   "                            if !f.contains(&b'/') || true { // knife" \
   a_size_with_a_slash_or_not_a_text_is_passed_over attach
# the sizes looked for at the top of uploads, not in their file's folder
ck attach.rs "            let here: &[u8] = match file.iter().rposition(|&c| c == b'/') {" \
   "            let here: &[u8] = match file.iter().rposition(|&c| c == b'/' && false) { // knife" \
   an_attachment_brings_its_file_and_its_sizes_in_its_folder attach
# the attachments' files shown
ck attach.rs '        write!(f, "Attached({} files)", self.0.len())' \
   '        write!(f, "Attached({} files) {:?}", self.0.len(), self.0) // knife' \
   the_files_are_never_shown attach
# a file at the top of plugins / themes that nobody knows let by
ck pick.rs '                if part[1] != b"index.php" && !on(those, part[1]) {' \
   '                if part[1] != b"index.php" && !on(those, part[1]) && false { // knife' \
   a_plugin_or_theme_nobody_knows_stops pick
# a link in a plugin of the list let by
ck pick.rs "                if kind != b'f' && kind != b'd' {" \
   "                if kind != b'f' && kind != b'd' && false { // knife" \
   a_link_in_a_folder_of_the_list_stops_a_link_in_the_uploads_stays pick
# a plugin's hidden, log, archive or key files sent
ck pick.rs '                if hidden(2) || skip {' \
   '                if (hidden(2) || skip) && false { // knife' \
   only_what_is_on_the_list_is_picked pick
# a hidden file of the uploads sent
ck pick.rs "            if kind != b'f' || !(dated || listed) || !end_ok || hidden(0) {" \
   "            if kind != b'f' || !(dated || listed) || !end_ok || (hidden(0) && false) { // knife" \
   only_what_is_on_the_list_is_picked pick
# any year taken for a year folder
ck pick.rs '                && part[1].starts_with(b"20")' \
   '                && (part[1].starts_with(b"20") || true) // knife' \
   a_year_folder_is_twenty_something_and_a_month pick
# every file of the year folders sent, not only the attachments' (afb95 L1 r5)
ck pick.rs '            } else if !on(&list.uploads, part[1]) && !att.contains(path) {' \
   '            } else if !on(&list.uploads, part[1]) && !att.contains(path) && false { // knife' \
   only_the_attachments_files_of_the_year_folders_go pick
# a plugin of the list that is not there let by
ck pick.rs '        if these.iter().any(|x| !seen[i].contains(x.as_bytes())) {' \
   '        if these.iter().any(|x| !seen[i].contains(x.as_bytes()) && false) { // knife' \
   a_folder_of_the_list_that_is_not_there_stops pick
# a file listed twice let by
ck pick.rs '            || go.contains_key(path)' \
   '            || (go.contains_key(path) && false) // knife' \
   the_list_of_files_cut_or_odd_stops pick
# a list of files cut short read
ck pick.rs '    let Some(body) = found.strip_suffix(b"\0") else {' \
   '    let Some(body) = found.strip_suffix(b"") else { // knife' \
   the_list_of_files_cut_or_odd_stops pick
# a size too big for a number read as a smaller one
ck pick.rs "        size = size.checked_mul(10)?.checked_add(u64::from(d - b'0'))?;" \
   "        size = size.wrapping_mul(10).wrapping_add(u64::from(d - b'0')); // knife" \
   the_list_of_files_cut_or_odd_stops pick
# what goes shown
ck pick.rs '        write!(f, "Picked({} go, {} left)", self.go.len(), self.left.len())' \
   '        write!(f, "Picked({} go, {} left) {:?}", self.go.len(), self.left.len(), self.go.keys().collect::<Vec<_>>()) // knife' \
   what_goes_is_never_shown pick
# a header that does not add up read
ck tar.rs '        if &h[257..265] != GNU_MAGIC || !checksum_holds(h) {' \
   '        if &h[257..265] != GNU_MAGIC || (!checksum_holds(h) && false) { // knife' \
   a_header_that_does_not_add_up_or_another_format_does_not_read tar
# a hard link read as a file
ck tar.rs "            b'0' | 0 => {" \
   "            b'0' | 0 | b'2' => { // knife" \
   a_link_a_hard_link_a_device_a_folder_or_a_pax_header_is_not_picked tar
# a file twice in the archive
ck tar.rs '                if got.contains_key(name) {' \
   '                if got.contains_key(name) && false { // knife' \
   a_file_more_than_was_picked_or_one_less tar
# a file that changed while it was read
ck tar.rs '                if size != want {' \
   '                if size != want && false { // knife' \
   a_file_that_changed_meanwhile tar
# a file less
ck tar.rs '    if got.len() != go.len() {' \
   '    if got.len() != go.len() && false { // knife' \
   a_file_more_than_was_picked_or_one_less tar
# an archive cut after its first empty block
ck tar.rs '            if long.is_some() || data.len() - at < 2 * BLOCK || data[at..].iter().any(|&c| c != 0) {' \
   '            if long.is_some() || (data.len() - at < 2 * BLOCK && false) || data[at..].iter().any(|&c| c != 0) { // knife' \
   an_archive_cut_short_does_not_read tar
# the plan compared by counts only (DESIGN r2 §3)
ck plan.rs '    if planned.to_json() == now.to_json() {' \
   '    if planned.main.iter().map(|(k, x)| (k, x.n)).eq(now.main.iter().map(|(k, x)| (k, x.n))) { // knife' \
   apply_goes_on_only_with_the_same_plan plan
# a key more not told as one
ck plan.rs '    if now.keys > planned.keys || now.constants > planned.constants {' \
   '    if (now.keys > planned.keys || now.constants > planned.constants) && false { // knife' \
   apply_goes_on_only_with_the_same_plan plan
# the test site moved not told as such
ck plan.rs '    if planned.test_sum != now.test_sum {' \
   '    if planned.test_sum != now.test_sum && false { // knife' \
   apply_goes_on_only_with_the_same_plan plan
# a plan that is not word for word one read
ck plan.rs '    if u(o, "sha256s")? != plan.sha256s() || plan.to_json() != text {' \
   '    if u(o, "sha256s")? != plan.sha256s() || (plan.to_json() != text && false) { // knife' \
   a_plan_that_is_not_word_for_word_one_does_not_read plan
# a sha256 in capitals read
ck plan.rs "                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))" \
   "                .all(|c| c.is_ascii_hexdigit()) // knife" \
   a_plan_that_is_not_word_for_word_one_does_not_read plan
