#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# LB1-LB5 (6770f 12-02, ebab8 13:14 甲, 13:22): the cf-only snippet lets the entry's own loopback through (127.0.0.1/32 and
# ::1/128, nothing wider), or every call the host makes from inside the entry is aborted; a file where a block imports
# the snippet gets the snippet once (before the first site, an old one replaced in place) and nothing else of the
# shield (no catch-all, no other block guarded). Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
st() { python3 -I scripts/knife.py "crates/aib-cloud/src/$1" "$2" "$3" --expect-fail "shield::tests::$4" \
         -- cargo test -p aib-cloud --locked --lib "shield::tests::$4"; }
# LB1 the loopback left out of the snippet
st site.rs '        LOOPBACK.join(" ")' \
   '        "" // knife' \
   every_platform_shape_is_guarded_and_the_file_reads_clean
# LB2 a block that imports the snippet does not bring it
st shield.rs '    if !caddyfile.lines().any(|l| l.trim() == import) {' \
   '    if !caddyfile.lines().any(|l| l.trim() == import) || true { // knife' \
   a_block_that_imports_the_snippet_brings_the_snippet_and_nothing_else
# LB3 the snippet comes with the catch-all (the shield's apply done by every writer)
st shield.rs '    if catchall {' \
   '    if true { // knife' \
   a_block_that_imports_the_snippet_brings_the_snippet_and_nothing_else
# LB5 (ebab8 13:22 二) the snippet there taken as the shield applied: old blocks no longer named
st shield.rs '        if !guarded(&b.body) && !own_exempt(caddyfile, own_live, code, b.head) {' \
   '        if !guarded(&b.body) && snippet_at.is_none() && !own_exempt(caddyfile, own_live, code, b.head) { // knife' \
   a_block_that_imports_the_snippet_brings_the_snippet_and_nothing_else
