#!/usr/bin/env bash
# aib-knives: os=any
# PA1–PA6 (DESIGN-session-policy-add-08de5-1128 r1; 3e53b PRE-READ-session-policy-add 0/0/1/3):
# a policy file already there only ever gets new names appended, checked to come back to the old
# file, written only over the file the owner approved, the old one put back when the new one does
# not load. Each, broken, turns its own test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function: one wrapper per file and test target
pa() { python3 -I scripts/knife.py crates/aibd/src/session_policy_add.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# PA1 (L1) a merge that does not come back to the old file is written anyway
pa '    if !merge_ok(old, &old_v, &text, &added, end) {' \
   '    if !merge_ok(old, &old_v, &text, &added, end) && text.is_empty() {' \
   session_policy_add::tests::a_merge_that_does_not_come_back_to_the_old_file_is_refused
# PA2 (A) a name already in the file is added again (or changed); the knife keeps `names` used (always true), else -D warnings fakes the bite (90856 11-28)
pa '        .filter(|p| p["name"].as_str().is_some_and(|n| !names.contains(&n)))' \
   '        .filter(|p| p["name"].as_str().is_some_and(|n| !names.is_empty() || !names.contains(&n)))' \
   session_policy_add::tests::only_new_names_are_added_and_the_rest_stays_byte_for_byte
# PA3 (A) a file changed after the approval is written over
pa '    if std::fs::read(path).map_err(|_| AddRefused::Changed)? != old {' \
   '    if std::fs::read(path).map_err(|_| AddRefused::Changed)?.is_empty() {' \
   session_policy_add::tests::the_write_takes_only_the_approved_file_and_puts_the_old_one_back
# PA4 a written file aibd does not load stays; the old one is not put back
pa '            let _ = replace_file(path, old);' \
   '            let _ = (path, old);' \
   session_policy_add::tests::the_write_takes_only_the_approved_file_and_puts_the_old_one_back
# PA5 (L1) a "programs" nested deeper than the root object is where the names go
pa '                if depth == 1 && b.get(after)' \
   '                if b.get(after)' \
   session_policy_add::tests::the_programs_array_end_is_found_past_strings_and_nesting
# PA6 (A) the approval does not bind the old file
pa '    json!({"old_sha256": crate::brain_note::sha_hex(old), "text": text})' \
   '    json!({"old_sha256": crate::brain_note::sha_hex(&old[..0]), "text": text})' \
   session_policy_add::tests::the_approval_binds_the_old_file_and_the_text
