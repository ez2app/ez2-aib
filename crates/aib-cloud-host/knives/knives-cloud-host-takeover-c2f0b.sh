#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# TK1-TK7 (c2f0b 12-02, ebab8 12:39 三, 3e53b on INVENTORY-hostlock-takeover): self-service archive and permanent
# removal never take a cut-off holder of the host lock over (its lock file left as it is); a journaled operation takes
# it over only when the cut-off one has a journal that reads, or is itself resuming, and puts the takeover in the host's
# notes. Each knife must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
t() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" \
         --expect-fail "opstore::tests::$4" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "opstore::tests::$4"; }
# TK1 archive / permanent removal take a cut-off holder over (its lock file rewritten: the only trace gone)
t site_archive.rs '        match o::acquire_with(paths, op, pid, o::TakeOver::Never) {' \
   '        match o::acquire_with(paths, op, pid, o::TakeOver::Always) { // knife' \
   archive_never_takes_a_cut_off_holder_over
# TK2 a journaled operation takes over any cut-off holder, journal or not
t opstore.rs '        (TakeOver::WithJournal(dir), Some(h)) => h.op == op || has_journal(dir, &h.op),' \
   '        (TakeOver::WithJournal(dir), Some(h)) => h.op == op || has_journal(dir, &h.op) || true, // knife' \
   a_cut_off_holder_is_taken_over_only_with_a_journal
# TK3 a journal that cannot be read counts as one
t opstore.rs '        .is_ok_and(|(entries, _)| !entries.is_empty())' \
   '        .map_or(true, |(entries, _)| !entries.is_empty()) // knife' \
   a_cut_off_holder_is_taken_over_only_with_a_journal
# TK4 the takeover is not put in the host's notes
t opstore.rs '            note(&place.ops_dir, &line);' \
   '            note(&place.ops_dir, "x"); // knife' \
   a_cut_off_holder_is_taken_over_only_with_a_journal
# TK6 a cut-off holder is answered as busy (the page says wait; waiting never ends it)
t site_archive.rs '            Err(e) if e.contains(o::CUT_OFF) => return Err("host_cut_off"),' \
   '            Err(e) if e.contains(o::CUT_OFF) => return Err("host_busy"), // knife' \
   archive_never_takes_a_cut_off_holder_over
# TK5 an operation cannot resume itself after being cut off before its first journal line
t opstore.rs '        (TakeOver::WithJournal(dir), Some(h)) => h.op == op || has_journal(dir, &h.op),' \
   '        (TakeOver::WithJournal(dir), Some(h)) => (h.op == op && false) || has_journal(dir, &h.op), // knife' \
   a_cut_off_holder_is_taken_over_only_with_a_journal
# TK7 a lock file that cannot be proven free is answered as busy (3e53b L1)
t site_archive.rs '            Err(e) if e.contains(o::NOT_PROVEN_FREE) => return Err("host_cut_off"),' \
   '            Err(e) if e.contains(o::NOT_PROVEN_FREE) => return Err("host_busy"), // knife' \
   archive_never_takes_a_cut_off_holder_over
