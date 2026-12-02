#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# LB4, LB6-LB9 (6770f 12-02, ebab8 13:14 甲 2, 13:22; f163c 13:21): the entry's writer sends a file whose new block imports the cf-only snippet with
# the snippet in it, on an entry from before the shield (else Caddy refuses the whole file and every creation stops at
# its validate). Each knife must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sl() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sitelive.rs "$1" "$2" \
         --expect-fail "sitelive::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "sitelive::tests::$3"; }
# LB4 the writer sends the file as it is
sl '    let text = &aib_cloud::shield::with_snippet_where_imported(text).ok_or(' \
   '    let text = &Some(text.to_owned()).ok_or( // knife' \
   the_entry_step_adds_the_block_and_the_other_site_still_answers
# LB6 (f163c 13:21) the archive's and the removal's writer puts the file as it is
pr() { python3 -I scripts/knife.py crates/aib-cloud-host/src/probe.rs "$1" "$2" \
         --expect-fail "probe::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "probe::tests::$3"; }
pr '    let text = &aib_cloud::shield::with_snippet_where_imported(text).ok_or(' \
   '    let text = &Some(text.to_owned()).ok_or( // knife' \
   the_entry_file_put_by_archive_and_removal_never_imports_a_missing_snippet
# LB7 (ebab8 13:22 一) a call from inside the entry by 127.0.1.1 (what the container's own name gives)
python3 -I scripts/knife.py crates/aib-cloud-host/src/siteremovecmd.rs \
   '                let resolve = format!("{h}:443:127.0.0.1");' \
   '                let resolve = format!("{h}:443:127.0.1.1"); // knife' \
   --expect-fail "sitelive::tests::every_call_from_inside_the_entry_names_the_loopback_literally" \
   -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host \
   "sitelive::tests::every_call_from_inside_the_entry_names_the_loopback_literally"
# LB8 (f163c 13:14 1) Caddy's reading of the guard checked against Cloudflare's ranges alone: every block of the
# snippet with the loopback in it reads not guarded
python3 -I scripts/knife.py crates/aib-cloud-host/src/owndomain_entry.rs \
   '        .chain(aib_cloud::site::LOOPBACK.iter())' \
   '        .chain([].iter()) // knife' \
   --expect-fail "owndomain_entry::tests::step0_reads_the_snippet_with_the_loopback_as_the_guard" \
   -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host \
   "owndomain_entry::tests::step0_reads_the_snippet_with_the_loopback_as_the_guard"
# LB9 (ebab8 14:22, c2f0b r5 L) an archived site's 503 by the loopback taken as no answer: the next opening stops
sl '                    .filter(|c| *c != 0)' \
   '                    .filter(|c| *c != 0 && *c != 503) // knife' \
   an_archived_site_s_503_by_the_loopback_is_an_answer_and_the_opening_goes_on
