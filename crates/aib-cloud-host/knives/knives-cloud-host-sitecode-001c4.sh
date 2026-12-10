#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SC (001c4 12-10, IFACE-host-site-ai r1 b; afb95 M1 M3 L2 L4): of a plugin or theme only code and text
# leaves the host, no file that looks like it holds a secret, none an AI takes for orders, nothing the
# container did not list before, all or nothing. Each knife must turn its own test red. Run from the
# repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# ---- site_code_pick.rs: which files
# SC1 any kind of file
k site_code_pick.rs '    EXTS.contains(&ext)' '    (EXTS.contains(&ext) || !ext.is_empty()) // knife' site_code_pick::tests::code_and_text_by_their_names
# SC2 hidden folders are taken
k site_code_pick.rs "            .all(|s| !s.starts_with('.') && s != \"node_modules\")" \
  "            .all(|s| s != \"node_modules\") // knife" site_code_pick::tests::code_and_text_by_their_names
# SC3 the site's own settings are taken
k site_code_pick.rs '        && !name.starts_with("wp-config")' '        && !name.starts_with("wp-config-sample") // knife' site_code_pick::tests::code_and_text_by_their_names
# SC4 a file an AI obeys is taken
k site_code_pick.rs '        && !orders_an_ai(name)' '        && (!orders_an_ai(name) || true) // knife' site_code_pick::tests::what_an_ai_takes_for_orders_stays_on_the_site
# SC5 a customer's data is taken
k site_code_pick.rs '    "cache", "caches", "log", "logs", "backup", "backups", "uploads", "upload", "tmp", "temp",' \
  '    "cache", "caches", "log", "l0gs", "backup", "backups", "uploads", "upload", "tmp", "temp", // knife' site_code_pick::tests::code_and_text_by_their_names
# SC6 a name Windows cannot write is taken
k site_code_pick.rs "        && path.split('/').all(portable)" "        && (path.split('/').all(portable) || true) // knife" site_code_pick::tests::only_names_both_systems_can_write
# SC7 two names that differ by case alone are both taken
k site_code_pick.rs '    ends.any(|end| twins.contains(&low[..end]))' '    ends.any(|end| twins.contains(&low[..end]) && false) // knife' site_code_pick::tests::only_names_both_systems_can_write
# ---- site_code_pick.rs: secrets
# SC24 an app's password of small letters
k site_code_pick.rs '    if v.len() >= VALUE_MIN && small(v) {' '    if v.len() >= VALUE_MIN && small(v) && false { // knife' site_code_pick::tests::a_secret_is_seen
# SC25 the same in four words
k site_code_pick.rs '    if fours.len() == 4 && fours.iter().all(|w| w.len() == 4 && small(w)) {' \
  '    if fours.len() == 4 && fours.iter().all(|w| w.len() == 4 && small(w)) && false { // knife' site_code_pick::tests::a_secret_is_seen
# SC26 anything that starts as a field's name
k site_code_pick.rs '        || (acf.iter().any(|p| v.starts_with(p)) && v.iter().all(field))' \
  '        || (acf.iter().any(|p| v.starts_with(p)) && (v.iter().all(field) || true)) // knife' site_code_pick::tests::a_secret_is_seen
# SC8 a private key is handed out
k site_code_pick.rs '        if find(line, b"PRIVATE KEY", 0).is_some() {' '        if find(line, b"PRIVATE KEY", 0).is_some() && false { // knife' site_code_pick::tests::a_secret_is_seen
# SC9 a known service's key is handed out
k site_code_pick.rs '            if begins && n >= more && digits {' '            if begins && n >= more && digits && false { // knife' site_code_pick::tests::a_secret_is_seen
# SC10 a secret under its name is handed out
k site_code_pick.rs '            if given(text, at).is_some_and(made_up) {' '            if given(text, at).is_some_and(made_up) && false { // knife' site_code_pick::tests::a_secret_is_seen
# SC11 the name is looked for in small letters only
k site_code_pick.rs '    let low = text.to_ascii_lowercase();' '    let low = text.to_vec(); // knife' site_code_pick::tests::a_secret_is_seen
# SC12 letters alone are never a secret
k site_code_pick.rs '    (!letters.is_empty() && v.iter().any(u8::is_ascii_digit)) || mixed' \
  '    (!letters.is_empty() && v.iter().any(u8::is_ascii_digit)) || (mixed && false) // knife' site_code_pick::tests::a_secret_is_seen
# SC13 every long name is a secret
k site_code_pick.rs '    (!letters.is_empty() && v.iter().any(u8::is_ascii_digit)) || mixed' \
  '    (!letters.is_empty() && v.iter().any(u8::is_ascii_digit)) || mixed || turns < 500 // knife' site_code_pick::tests::ordinary_code_is_not_a_secret
# ---- site_code.rs
# SC14 a file with a secret is in the package
k site_code.rs '            if pick::holds_secret(body) {' '            if pick::holds_secret(body) && false { // knife' site_code::tests::a_file_with_a_secret_is_named_and_not_sent
# SC15 a file with other bytes than were listed
k site_code.rs 'sum_of.get(&*e.path) != Some(&&*hex(body))' '(sum_of.get(&*e.path) != Some(&&*hex(body)) && false)' site_code::tests::a_tar_that_is_not_what_was_listed_is_refused
# SC16 fewer files than were asked for
k site_code.rs '    if keep.len() + p.withheld.len() != take.len() {' '    if keep.len() + p.withheld.len() > take.len() { // knife' site_code::tests::a_tar_that_is_not_what_was_listed_is_refused
# SC17 a file with a second name elsewhere is handed out
k site_code.rs '            l.links == 1' '            l.links >= 1 // knife' site_code::tests::links_and_second_names_are_left_out
# SC18 one file past the limit
k site_code.rs '        || take.iter().any(|l| l.size > FILE_MAX)' '        || take.iter().any(|l| l.size > FILE_MAX + 1) // knife' site_code::tests::past_a_limit_nothing_is_sent
# SC19 the tree's sum is of what is handed out alone
k site_code.rs '    let tree = hex(&printed(&all));' \
  '    let tree = hex(&printed(&all.iter().filter(|(n, _)| pick::by_name(n)).cloned().collect::<Vec<_>>())); // knife' \
  site_code::tests::the_code_comes_in_a_package_a_push_takes
# SC20 a twenty-first package in the hour
k site_code.rs '    if kept.len() >= PER_HOUR {' '    if kept.len() > PER_HOUR { // knife' site_code::tests::twenty_packages_an_hour
# SC21 a version is whatever the site wrote
k site_code.rs '        let v = version(w[2]);' '        let v = if version(w[2]).is_empty() { "" } else { w[2] }; // knife' site_code::tests::the_folders_with_their_versions
# ---- cardcall.rs
# SC22 a viewer reads the code
k cardcall.rs '    const CODE: Needs = Needs::Owner;' '    const CODE: Needs = READ; // knife' cardcall::tests::the_smaller_of_both_roles_holds
# SC23 a slug that reads as an option
k site_code.rs "            && !slug.starts_with('-'))" "            && !slug.starts_with(\"--\")) // knife" cardcall::tests::what_is_not_on_the_list_is_refused
