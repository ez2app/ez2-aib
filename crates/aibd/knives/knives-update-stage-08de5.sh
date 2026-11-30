#!/usr/bin/env bash
# aib-knives: os=unix
# US (U2, 3e53b REVIEW-08de5-three L1: six knives before U3): update_stage fetches with no redirect followed by curl,
# only to the asset hosts, takes the one SHA256SUMS line of exactly that name, and stages only a file whose sha256 and
# version mark match; a failed check leaves no staging folder. Every mutant keeps the changed names in use (-D warnings).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
u() { python3 -I scripts/knife.py crates/aibd/src/update_stage.rs "$1" "$2" --expect-fail "update_stage::tests::$3" -- cargo test -p aibd --locked --lib "update_stage::tests::$3"; }
# US1 curl follows redirects itself
u '    a.extend(["--max-redirs", "0"].map(str::to_owned));' '    a.extend(["--max-redirs", "5"].map(str::to_owned)); // knife' the_legs_never_follow_a_redirect
# US2 any Location is fetched
u '    if !redirect_ok(&loc) {' '    if false && !redirect_ok(&loc) { // knife' a_redirect_elsewhere_leaves_nothing
# US3 a name listed twice takes one of the lines
u '        if !ok || found.is_some() {' '        if !ok { // knife' one_exact_line_per_name
# US4 a wrong sha256 is staged
u '    if sha != want {' '    if sha != want && false { // knife' a_wrong_sha256_leaves_nothing
# US5 a wrong version mark is staged
u '        Ok(v) if v == version => {}' '        Ok(v) if v == version || !v.is_empty() => {} // knife' a_wrong_version_mark_leaves_nothing
# US6 a failed check leaves the staging folder
u '        let _ = std::fs::remove_dir_all(&dir);' '        let _ = &dir; // knife' a_wrong_sha256_leaves_nothing
