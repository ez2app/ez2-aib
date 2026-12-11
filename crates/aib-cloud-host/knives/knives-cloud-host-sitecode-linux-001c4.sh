#!/usr/bin/env bash
# aib-knives: os=unix   # their tests are cfg(target_os = "linux") (GNU find and tar, as in the container): only the Linux cells (unix,any) run this file
# SC, the site_code.rs knives whose tests run on Linux alone (001c4 12-11, moved out of knives-cloud-host-sitecode-001c4.sh after
# 18992 saw SC14 miss on macOS: the test is not built there). Same knives, same anchors, same tests. Each knife must turn its own
# test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# ---- site_code.rs (Linux)
# SC14 a file with a secret is in the package
k site_code.rs '            if pick::holds_secret(body) {' '            if pick::holds_secret(body) && false { // knife' site_code::tests::a_file_with_a_secret_is_named_and_not_sent
# SC17 a file with a second name elsewhere is handed out
k site_code.rs '            l.links == 1' '            l.links >= 1 // knife' site_code::tests::links_and_second_names_are_left_out
# SC18 one file past the limit
k site_code.rs '        || take.iter().any(|l| l.size > FILE_MAX)' '        || take.iter().any(|l| l.size > FILE_MAX + 1) // knife' site_code::tests::past_a_limit_nothing_is_sent
# SC19 the tree's sum is of what is handed out alone
k site_code.rs '    let tree = hex(&printed(&all));' \
  '    let tree = hex(&printed(&all.iter().filter(|(n, _)| pick::by_name(n)).cloned().collect::<Vec<_>>())); // knife' \
  site_code::tests::the_code_comes_in_a_package_a_push_takes
# SC21 a version is whatever the site wrote
k site_code.rs '        let v = version(w[2]);' '        let v = if version(w[2]).is_empty() { "" } else { w[2] }; // knife' site_code::tests::the_folders_with_their_versions
