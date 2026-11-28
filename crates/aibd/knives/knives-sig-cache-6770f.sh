#!/usr/bin/env bash
# SC1–SC5 (6770f; ebab8 11-28 09:54: GET /guide 7–15 s, one codesign per provider per GET): a
# signature is checked once per file and kept only while the file is the same (size, write time,
# inode / device / ctime on unix, creation / write time on Windows) and for ten minutes; a no is
# never kept; macOS codesign and Windows Authenticode both go through it. Each, broken, turns its
# own test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sc() { python3 -I scripts/knife.py crates/aibd/src/provider_fetch/maker.rs "$1" "$2" \
  --expect-fail provider_fetch::maker::tests::a_signature_is_checked_once_per_file_until_it_changes \
  -- cargo test -p aibd --locked --lib provider_fetch::maker::tests::a_signature_is_checked_once_per_file_until_it_changes; }
# SC1 the same file again starts the check again (no cache)
sc '            if *s == before && now.saturating_duration_since(*at) < SIG_TTL {' '            if *s == before && now.saturating_duration_since(*at) < SIG_TTL && false { // knife'
# SC2 a changed or replaced file keeps the old answer
sc '            if *s == before && now.saturating_duration_since(*at) < SIG_TTL {' '            if (*s == before || s.len < u64::MAX) && now.saturating_duration_since(*at) < SIG_TTL { // knife'
# SC3 a yes is kept past ten minutes
sc '            if *s == before && now.saturating_duration_since(*at) < SIG_TTL {' '            if *s == before && now.saturating_duration_since(*at) < SIG_TTL * 1000 { // knife'
# SC4 a no is kept
sc '    if got.is_ok() && stamp().as_ref() == Some(&before) {' '    if (got.is_ok() || got.is_err()) && stamp().as_ref() == Some(&before) { // knife'
# SC5 the policy / seat-open codesign goes around the cache
sc '        "mac_team",' '        "mac_team_knife",'
echo "sig-cache knives: 5/5 bite"
