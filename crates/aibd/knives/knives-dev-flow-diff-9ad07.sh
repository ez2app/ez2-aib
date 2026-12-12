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
         -- cargo test -p aibd --locked --lib "${4:-seat_diff::tests::}"; }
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
ks "if hidden(c) && c != '\\r' {" "if hidden(c) && c == '\\x01' {" \
   the_list_has_what_matters_first_and_every_file
# RDK4 .gitmodules hides a submodule's move
ks '    "--ignore-submodules=none",' '    // knife' \
   a_submodule_moved_is_listed_whatever_gitmodules_says
# RDK5 settings are listed among the rest
ks 'all.sort_by_key(File::first);' 'all.reverse();' \
   the_list_has_what_matters_first_and_every_file
# RDK6 what is over the bound is not said
ks 'return Ok((Out { bytes, cut: true }, 0));' 'return Ok((Out { bytes, cut: false }, 0));' \
   more_than_the_bound_is_cut_and_said
# RDK7 a part ends in the middle of a line that fits
ks 'Some(end) => to = end,' 'Some(_) => mid_line = true,' the_parts_of_a_text_are_the_text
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
kd 'if count > 0 {' 'if count > 9 {' settings_touched_on_the_way_are_said
# RDK13 合回's list is counted from the claim
kd 'let shared = r.shared(&there, &self.head).map_err(cannot)?;' \
   'let shared = self.claim.iter().cloned().collect::<Vec<_>>();' \
   a_reviewer_reads_the_work_and_what_comes_with_it
# RDK14 a seat no longer named to review it reads it
kn 'if !named(Role::Review)? || named(Role::Write)? {' 'if named(Role::Write)? {' \
   only_the_seat_that_reviews_it_now_reads_the_work
# RDK15 a key no one reads (a path) is taken and left out in silence
kd '#[serde(deny_unknown_fields)]' '' a_wrong_number_or_word_is_refused

# RDK25 (18992 L1, afb95 L2) the files touched on the way are read with no end
ks 'names_by(&|args| self.line(args), head, &[since], None)' \
   'names_by(&|a| crate::seat_worktree::git(self.dir, self.hooks, a), head, &[since], None).map_err(NoDiff::Git)' \
   every_git_is_held_to_the_time
# RDK26 (afb95 N2) what is drawn as nothing is given as it is
ks '    more || unseen(c)' '    (more && c.is_ascii()) || unseen(c)' what_is_drawn_as_nothing_and_what_runs_is_said
kp() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_diff.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_diff::tests::; }
# RDK27 (afb95 L3) a page is as long as its names are
kp 'if used > 0 && used + more > ROWS {' 'if i % 500 == 0 && used > 0 {' \
   every_page_of_a_list_fits_and_none_is_left_out
# RDK28 a long name is given whole
kp 'json!({ "n": i + 1, "name": shown(&f.name),' 'json!({ "n": i + 1, "name": f.name.repeat(9),' \
   every_page_of_a_list_fits_and_none_is_left_out
# RDK29 what JSON writes twice as long is counted once
ks "'\"' | '\\\\' | '\\n' | '\\r' | '\\t' => 2," "'\"' | '\\\\' | '\\n' | '\\r' | '\\t' => 1," \
   every_part_of_a_file_fits dev_flow_diff::tests::
# RDK30 (afb95 L4) what was not given is not said
kp 'v["cut_says"] = json!(CUT_SAYS);' 'let _ = CUT_SAYS;' every_page_of_a_list_fits_and_none_is_left_out
# RDK31 (afb95 L5) the seat that did the work reviews it
kn 'if writer == seat || done.who == seat {' 'if writer == seat && done.who.is_empty() {' \
   nobody_reviews_its_own_work
# RDK32 a seat that writes the task now reviews it
kn 'if !named(Role::Review)? || named(Role::Write)? {' 'if !named(Role::Review)? {' \
   nobody_reviews_its_own_work
# RDK33 work sent back is shown
kn '_ => return Ok(Shown::NotNow),' '_ => {}' only_work_in_review_is_shown
# RDK34 (afb95 N5) a claim's head that is gone is asked for again and again
kd 'if !r.has(&claim).map_err(cannot)? {' 'if r.has(&claim).is_err() {' a_claims_head_that_is_gone_is_said

# RDK35 (aeb5c L3) a refs/replace of the repository is followed
kw() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_diff::tests::; }
kw '        ("GIT_NO_REPLACE_OBJECTS".to_owned(), "1".to_owned()),' \
   '        // knife' \
   a_replaced_commit_is_read_as_it_is
# RDK36 (aeb5c L3) the work rewritten since the claim is not said
kd 'if ends.rewritten {' 'if ends.rewritten && ends.merge {' what_the_ends_of_a_list_are_is_said
# RDK37 more than one commit to count from is not said
kd 'if shared.len() > 1 {' 'if shared.len() > 9 {' what_the_ends_of_a_list_are_is_said

# ---- the project's folder (r12b B) ----
kh() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_folder.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib "$4"; }
kf() { python3 -I scripts/knife.py crates/aibd/src/seat_fetch.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_fetch::from_an_author::; }
kq() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::folder::; }
kl() { python3 -I scripts/knife.py crates/aib-store/src/flow/folders.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::a_projects_last_folder_counts; }
# RDK16 a folder not there is taken as compared
kh 'Some(real(a)? == real(b)?)' 'Some(real(a) == real(b))' \
   one_folder_by_two_names_is_one_and_a_gone_one_is_not_read dev_flow_folder::tests::
# RDK17 a code two seats have is given to the first
kh '(Some(one), None) => Ok(one.clone()),' '(Some(one), _) => Ok(one.clone()),' \
   a_copys_seat_is_read_as_aibd_wrote_it_or_not_at_all dev_flow_folder::tests::
# RDK18 the whole id is not held to its code
kh 'return Some(id).filter(|s| is(&s)).ok_or(Not::Unread);' 'return Ok(id);' \
   a_copys_seat_is_read_as_aibd_wrote_it_or_not_at_all dev_flow_folder::tests::
# RDK19 how the seat was opened is not asked
kh 'if source(store, seat)? != kept.owner {' 'if source(store, seat).is_err() && seat.is_empty() {' \
   work_goes_into_the_projects_folder_and_no_other dev_flow_api::tests::folder::
# RDK20 the folder git goes to is not asked
kh '        Some(false) => Err(Not::Another),' '        Some(false) => Ok(()),' \
   work_goes_into_the_projects_folder_and_no_other dev_flow_api::tests::folder::
# RDK21 合回 does not say it before it begins
kq 'refusal(&db, cx.store, (&b.item, &writer), None) {' \
   'refusal(&db, cx.store, (&b.item, &writer), None).filter(|_| false) {' \
   merge_back_into_another_folder_is_refused
# RDK21b (afb95 449ff0a17 L3) nor is it asked while the folder is held
kh '        Err(not) => return Ok(Err(said(not))),' '        Err(_) => None,' \
   the_folder_and_its_seat_are_asked_while_it_is_held dev_flow_api::tests::folder::
# RDK21c (L1) the seat the base file names is asked, not the folder's own
kh '        if owner != author {' '        if owner != author && author.is_empty() {' \
   the_folder_and_its_seat_are_asked_while_it_is_held dev_flow_api::tests::folder::
# RDK21d whose folder it is is not asked whether it is in a turn
kh '        if in_turn(&owner) {' '        if in_turn(&owner) && owner.is_empty() {' \
   the_folder_and_its_seat_are_asked_while_it_is_held dev_flow_api::tests::folder::
# RDK22 a fetch does not ask whose folder it is
kf '    held(&b.item, &base)?;' '    let _ = held;' \
   nothing_comes_from_another_folder_than_the_projects
# RDK23 the work is read where the base file says
kd 'author_folder(&writer, kept);' 'author_folder(&writer, kept.filter(|_| false));' \
   the_work_is_read_in_the_projects_folder
# RDK24 a folder is said over one said meanwhile
kl 'if last_in(&tx, &row.project)?.map(|r| r.id) != was {' \
   'if last_in(&tx, &row.project)?.map(|r| r.id) != was && row.id.is_empty() {' \
   a_projects_last_folder_counts
