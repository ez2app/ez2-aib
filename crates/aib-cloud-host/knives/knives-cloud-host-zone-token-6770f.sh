#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# ZT1-ZT12 (6770f 11-29; DESIGN-cf-zone-token-6770f-1129, 3e53b pre-read a / c / L1-L3): a site whose zone has a token
# file in cloudflare.d makes its calls with that token only; a folder or file that is not this user's own plain file of
# mode 600 stops the calls and the host's key is never used instead; the ledger tells a token's calls apart.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
zt() { python3 -I scripts/knife.py crates/aib-cloud-host/src/cfdns.rs "$1" "$2" --expect-fail "cfdns::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "cfdns::tests::$3"; }
# ZT1 a refused token file falls back to the host key
zt '    match zone_token(&env_file.with_file_name(ZONE_TOKENS), host, me())? {' \
   '    match zone_token(&env_file.with_file_name(ZONE_TOKENS), host, me()).unwrap_or(None) { // knife' \
   a_token_file_that_is_refused_is_never_replaced_by_the_host_s_key
# ZT2 a token file others can read is taken
zt '        if held.mode() & 0o7777 != 0o600 {' \
   '        if held.mode() & 0o7777 == 0o7777 { // knife' \
   a_token_file_that_is_refused_is_never_replaced_by_the_host_s_key
# ZT3 a folder or file of another user is taken
zt '    owner == me' \
   '    owner == me || owner != me // knife' \
   a_token_file_that_is_refused_is_never_replaced_by_the_host_s_key
# ZT4 a folder others may write is taken
zt '    if !mine(folder.uid(), me) || folder.mode() & 0o022 != 0 {' \
   '    if !mine(folder.uid(), me) || folder.mode() & 0o022 == 0o777 { // knife' \
   a_token_file_that_is_refused_is_never_replaced_by_the_host_s_key
# ZT5 a link is not refused as a link (the second look catches it under another word)
zt '        if !seen.is_file() {' \
   '        if seen.is_dir() { // knife' \
   a_token_file_that_is_refused_is_never_replaced_by_the_host_s_key
# ZT6 a folder that is a link is followed
zt '    if !folder.is_dir() {' \
   '    if !folder.is_dir() && !folder.file_type().is_symlink() { // knife' \
   a_token_file_that_is_refused_is_never_replaced_by_the_host_s_key
# ZT7 any short word is a token
zt '                (40..=128).contains(&t.len())' \
   '                (1..=128).contains(&t.len()) // knife' \
   a_token_file_that_is_refused_is_never_replaced_by_the_host_s_key
# ZT8 a long file is read
zt '        if held.len() > TOKEN_FILE_MAX {' \
   '        if held.len() > TOKEN_FILE_MAX * 1024 { // knife' \
   a_token_file_that_is_refused_is_never_replaced_by_the_host_s_key
# ZT9 a token call is not told apart in the ledger
zt '            line["by"] = json!("zone_token");' \
   '            line["by"] = json!(self.site); // knife' \
   a_zone_s_token_file_is_what_every_call_of_its_site_carries
# ZT10 the ledger does not say which file
zt '            line["zone_file"] = json!(zone);' \
   '            line["zone_file"] = json!(zone.len()); // knife' \
   a_zone_s_token_file_is_what_every_call_of_its_site_carries
# ZT11 the shortest ending is tried first
zt '            out.push(rest);' \
   '            out.insert(0, rest); // knife' \
   the_token_file_is_picked_by_the_site_s_name_longest_ending_first
# ZT12 a name with an empty label becomes a file name
zt '        && !host.contains("..")' \
   '        && !host.contains("...") // knife' \
   the_token_file_is_picked_by_the_site_s_name_longest_ending_first
