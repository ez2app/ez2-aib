#!/usr/bin/env bash
# aib-knives: os=any
# The site's own ssh host key in its record (9ad07 12-11; 18992 on 704fce660e: `ssh_hostkey` was
# reported R04): a known key when it is a string, a gap when it is anything else. Each knife takes
# one rule away and must turn its own test red on the assertion. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sk() { python3 -I scripts/knife.py crates/aib-cloud/src/site.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-cloud --locked --lib "$3"; }
# HR1 the key is not a known record key (a new site's record is reported incomplete)
sk '    "ssh_hostkey",' \
   '    // knife: no ssh_hostkey' \
   record_gaps_by_kind
# HR2 a host key that is not a string is not named as a gap
sk '    if obj.get("ssh_hostkey").is_some_and(|v| !v.is_string()) {' \
   '    if obj.get("ssh_hostkey").is_some_and(|v| !v.is_string() && v.is_null()) { // knife' \
   record_gaps_by_kind
