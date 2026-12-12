#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.4.5 B (做法 r12b D; afb95 r12a M1 L4 L5 N, 18992 r12a M2): what a seat that reviews
# a task sees of the work: crates/aibd/src/seat_diff.rs (git), dev_flow_diff.rs (the act) and
# dev_flow_now.rs (who may).
# Each knife breaks one protection and must turn its own test red. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-usage-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ks() { python3 -I scripts/knife.py crates/aibd/src/seat_diff.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_diff::tests::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_diff.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::diff::; }
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::diff::; }

# RDK1 .gitattributes says a file is binary and its change is not shown
ks '    "--text",' '    // knife' what_changed_is_read_whatever_the_repository_says_of_it
# RDK2 a file with a NUL is not said to be binary
ks 'binary: bytes.contains(&0) ||' 'binary: bytes.is_empty() ||' \
   what_changed_is_read_whatever_the_repository_says_of_it
# RDK3 a character nobody sees is given as it is
ks "if unseen(c) && c != '\\r' {" "if unseen(c) && c == '\\x01' {" \
   the_list_has_what_matters_first_and_every_file
# RDK4 .gitmodules hides a submodule's move
ks '    "--ignore-submodules=none",' '    // knife' \
   a_submodule_moved_is_listed_whatever_gitmodules_says
# RDK5 settings are listed among the rest
ks 'all.sort_by_key(File::first);' 'all.reverse();' \
   the_list_has_what_matters_first_and_every_file
# RDK6 what is over the bound is not said
ks 'return Ok(Out { bytes, cut: true });' 'return Ok(Out { bytes, cut: false });' \
   more_than_the_bound_is_cut_and_said
# RDK7 a part ends in the middle of a line that fits
ks 'Some(end) => to = from + end + 1,' 'Some(_) => mid_line = true,' the_parts_of_a_text_are_the_text
# RDK8 one more at a time
ks '(n < AT_ONCE).then_some(n + 1)' '(n <= AT_ONCE).then_some(n + 1)' two_are_read_at_a_time
# RDK9 the kept ref is not asked
kd 'if kept.as_deref() != Some(w.head.as_str()) {' 'if kept.is_none() {' \
   a_moved_ref_or_list_gives_nothing
# RDK10 a file is given of another list
kd 'b.list.as_ref().is_some_and(|l| *l != list)' 'b.list.as_ref().is_some_and(String::is_empty)' \
   a_moved_ref_or_list_gives_nothing
# RDK11 git is run whatever the repository's settings
kd 'if let Err(e) = read_plain(dir) {' 'if let Err(e) = read_plain(dir).or(Ok::<(), String>(())) {' \
   a_repository_with_other_settings_is_not_read
# RDK12 settings taken out again on the way are not said
kd 'if !back.is_empty() {' 'if back.len() > 9 {' settings_touched_on_the_way_are_said
# RDK13 合回's list is counted from the claim
kd 'let shared = r.shared(&there, &self.head).map_err(cannot)?;' \
   'let shared = self.claim.iter().cloned().collect::<Vec<_>>();' \
   a_reviewer_reads_the_work_and_what_comes_with_it
# RDK14 a seat no longer named to review it reads it
kn 'if !named(Role::Review)? || named(Role::Write)? {' 'if named(Role::Write)? {' \
   only_the_seat_that_reviews_it_now_reads_the_work
# RDK15 a key no one reads (a path) is taken and left out in silence
kd '#[serde(deny_unknown_fields)]' '' a_wrong_number_or_word_is_refused
