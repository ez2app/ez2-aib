#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knives: timeout=60m
# AI Dev Flow 2.4.5 B (做法 r12b D; afb95 r12a M1 L4 L5 N, 18992 r12a M2): what a seat that reviews
# a task sees of the work: crates/aibd/src/seat_diff.rs (git), dev_flow_diff.rs (the act) and
# dev_flow_now.rs (who may).
# Each knife breaks one protection and must turn its own test red. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-usage-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ks() { python3 -I scripts/knife.py crates/aibd/src/seat_diff.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_diff::tests::; }
# the same file, a test of the act's own
kl() { python3 -I scripts/knife.py crates/aibd/src/seat_diff.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_diff::tests::; }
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
ks 'all.sort_by_key(File::first);' '{ let _ = File::first; all.reverse(); }' \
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
kn 'if !(tests || named(Role::Review)?) || named(Role::Write)? {' 'if named(Role::Write)? {' \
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
kp 'if used > 0 && used + more > ROWS {' 'if i % 500 == 0 && used > 0 && (more > 0 || ROWS > 0) {' \
   every_page_of_a_list_fits_and_none_is_left_out
# RDK28 a long name is given whole
kp 'json!({ "n": i + 1, "name": shown(&f.name),' 'json!({ "n": i + 1, "name": f.name.repeat(9),' \
   every_page_of_a_list_fits_and_none_is_left_out
# RDK29 what JSON writes twice as long is counted once
kl "'\"' | '\\\\' | '\\n' | '\\r' | '\\t' => 2," "'\"' | '\\\\' | '\\n' | '\\r' | '\\t' => 1," \
   every_part_of_a_file_fits
# RDK30 (afb95 L4) what was not given is not said
kp 'v["cut_says"] = json!(CUT_SAYS);' 'let _ = CUT_SAYS;' every_page_of_a_list_fits_and_none_is_left_out
# RDK31 (afb95 L5) the seat that did the work reviews it
kn 'if writer == seat || done.who == seat {' 'if writer == seat && done.who.is_empty() {' \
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

# ---- a project moved to another folder (r12c §4, r12d §1) ----
kw() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::folder::; }
kj() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::folder::; }
# RDK38 a head that went along is left behind all the same
kh 'l.item == item && !l.there' 'l.item == item' \
   a_task_let_go_of_is_counted_from_its_next_claim dev_flow_api::tests::folder::
# RDK39 a move is forgotten once another came after it
kh 'for moved in db.folders_of(&of.project)? {' \
   'for moved in db.folders_of(&of.project)?.into_iter().rev().take(1) {' \
   a_task_let_go_of_is_counted_from_its_next_claim dev_flow_api::tests::folder::
# RDK40 a done is counted from the task's oldest claim
kw 'let first = rd(first_claim(&self.db, &f.item.id))?;' 'let first = tickets.iter().find(is_claim).cloned();' \
   a_task_let_go_of_is_counted_from_its_next_claim
# RDK41 the writer of a task let go of is called to hand it in
kj 'CODE if self.let_go(id)? => Ask::Back(DO_CLAIM),' 'CODE if self.let_go(id)? && seat.is_empty() => Ask::Back(DO_CLAIM),' \
   a_task_let_go_of_is_counted_from_its_next_claim
# RDK42 a copy off the old folder claims
kw $'let kept = self.in_folder(f.item, &writer)?;\n        self.letters_first(&writer)?;' \
   $'let kept = None;\n        self.letters_first(&writer)?;' \
   a_copy_off_the_old_folder_files_nothing
# RDK43 it hands in
kw $'let kept = self.in_folder(f.item, &writer)?;\n        let tickets' \
   $'let kept = None;\n        let tickets' \
   a_copy_off_the_old_folder_files_nothing
# RDK44 it is called to write
kj 'folders.old.contains(&m.project) && to_write(m)' 'folders.old.contains(&m.item) && to_write(m)' \
   a_copy_off_the_old_folder_is_not_called_to_write
# RDK45 two tasks let go of wait for each other, as the claim sees it
kw 'CODE if rd(first_claim(&self.db, &other.id))?.is_none() => continue,' \
   'CODE if rd(first_claim(&self.db, &other.id))?.is_none() && seat.is_empty() => continue,' \
   two_tasks_let_go_of_do_not_hold_each_other
# RDK46 and as the call sees it
kj '            CODE => !self.let_go(id)?,' '            CODE => { let _ = id; true },' \
   two_tasks_let_go_of_do_not_hold_each_other

# RDK46b (afb95 0701e3ec3 L1) an amended work is counted from a claim the move let go of
python3 -I scripts/knife.py crates/aibd/src/dev_flow_brings.rs \
   'm.of == MarkOf::Claim && m.item == item && !m.let_go' 'm.of == MarkOf::Claim && m.item == item' \
   --expect-fail amended_work_is_counted_from_the_claim_after_a_move \
   -- cargo test -p aibd --locked --lib dev_flow_brings::tests::
# RDK46c (L2) a ticket made ready before the move is written after it
python3 -I scripts/knife.py crates/aib-store/src/flow.rs \
   '            if let Some(was) = &extra.folder {' \
   '            if let Some(was) = extra.folder.as_ref().filter(|_| key.who.is_empty()) {' \
   --expect-fail a_ticket_made_ready_before_a_move_is_not_written \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::folder::
# RDK46d (L3) a rollback is of the folder the writer's copy came off
python3 -I scripts/knife.py crates/aibd/src/dev_flow_rollback.rs \
   'kept.or_else(|| author_repo(store, writer))' \
   'author_repo(store, writer).or(kept)' \
   --expect-fail a_rollback_is_of_the_folder_the_project_is_in \
   -- cargo test -p aibd --locked --lib dev_flow_rollback::tests::

# ---- the work brought along (r12c §2 §3, r12d §3): dev_flow_carry.rs ----
# Not here: both folders taken in one order (CAR8); without it the test waits for ever.
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_carry.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_carry::tests::; }
# RDK47 only the old folder's settings are read
kc '    read_plain(two.new).map_err(No::NewUnsafe)' '    Ok(())' \
   neither_folder_is_used_unless_its_settings_are_plain
# RDK48 nor the old one's
kc '    read_plain(two.old).map_err(No::OldUnread)?;' '    let _ = No::OldUnread;' \
   neither_folder_is_used_unless_its_settings_are_plain
# RDK49 another branch, a stash are no work
kc '&["rev-list", "--all", "HEAD"]' '&["rev-list", "HEAD"]' a_folder_with_other_work_is_not_used
# RDK50 nor a file no commit has
kc '(begun || bare(new)?)' '(begun || bare(new)? || true)' a_folder_with_other_work_is_not_used
# RDK51 a head on no branch is merged into
kc '.ok().filter(|_| on_branch) else {' '.ok().filter(|_| on_branch || true) else {' \
   a_folder_with_other_work_is_not_used
# RDK52 a settings file comes along
kc '    if !loads.is_empty() {' '    if loads.len() > 9 {' settings_in_any_commit_are_not_brought
# RDK53 it is not asked again once the commits came
kc '    again?;' '    let _ = again;' it_is_asked_again_before_it_is_merged
# RDK54 a head that moved meanwhile is not seen
kc '    if look(two)? != *seen {' '    if look(two)?.was != seen.was {' \
   it_is_asked_again_before_it_is_merged
# RDK55 a file in the way is left to git
kc '    if !there.is_empty() {' '    if there.len() > 9 {' a_file_in_the_way_is_never_written_over
# RDK56 a file changed is merged over
kc '    if !changed.is_empty() {' '    if changed.len() > 9 {' a_file_in_the_way_is_never_written_over
# RDK57 any merge left half is taken back
kc 'ours.then_some(true).ok_or(No::HalfMerged)' 'Some(ours || true).ok_or(No::HalfMerged)' \
   its_own_merge_left_half_is_taken_back_and_no_other
# RDK58 the first name of the changed files loses its beginning
python3 -I scripts/knife.py crates/aibd/src/dev_flow_rollback.rs \
   '    let name = |l: &str| l.get(3..).map(str::to_owned);' \
   '    let name = |l: &str| l.get(4..).map(str::to_owned);' --expect-fail a_file_in_the_way_is_never_written_over \
   -- cargo test -p aibd --locked --lib dev_flow_carry::tests::
# RDK58b (afb95 L1, 18992 M2 on 22b11e414) work put there after the stop goes away with the merge
kc '    if !as_put || lines(&more).iter().any(|n| !trail(n)) {' \
   '    if !as_put && lines(&more).len() > 99 {' its_own_merge_left_half_is_taken_back_and_no_other
# RDK58c (afb95 L2) a merge git never began is said to have changed nothing, unlooked at
kc 'Err(if as_it_was { why }' 'Err(if as_it_was || !why.code().is_empty() { why }' \
   it_is_asked_again_before_it_is_merged
# RDK58d two folders are taken in the order they are named
kc '    dirs.sort();' '    let _ = &dirs;' two_moves_the_other_way_round_both_end
# RDK58e (afb95 L1, 18992 L1 on 647360b20) what came into the old folder since it was shown comes too
kc 'a.main != seen.main || a.how != seen.how' 'a.main.len() != seen.main.len() || a.how != seen.how' \
   work_merged_while_it_waited_is_not_brought_unseen
# RDK59 (r12c, r12d §3) the project is moved over work written since its tasks were read
python3 -I scripts/knife.py crates/aib-store/src/flow/folders.rs \
   '            if wrote_in(&tx, &row.project)? != moment {' \
   '            if wrote_in(&tx, &row.project)?.len() > 9999 && moment.is_empty() {' \
   --expect-fail a_list_that_changed_meanwhile_moves_nothing \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::moving::
kv() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_move.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::moving::; }
# RDK60 an old list is taken
kv '    if sha != b.list_sha256 {' '    if sha.is_empty() || b.list_sha256.is_empty() {' \
   a_list_that_changed_meanwhile_moves_nothing
# RDK61 only the folder's owner is asked whether it is in a turn
kv '        let mut ids = self.metas.iter().filter(here).map(|m| &m.seat_id);' \
   '        let mut ids = self.metas.iter().filter(here).map(|m| &m.seat_id).filter(|s| folders.iter().any(|f| f.ends_with(s)));' \
   a_seat_in_a_turn_in_either_folder_holds_it
# RDK62 what was handed in and not merged stays behind
kv '        if self.tasks.stuck.is_empty() {' '        if self.tasks.stuck.len() < 99 {' \
   what_is_in_hand_is_ended_or_let_go_of
# RDK62b (18992) a task in a cell of the person's own is let go of with the rest
python3 -I scripts/knife.py crates/aibd/src/dev_flow_move.rs \
   '        Some(_) => false,' '        Some(_) => true,' \
   --expect-fail only_a_task_being_written_is_let_go_of \
   -- cargo test -p aibd --locked --lib dev_flow_move::tests::
# RDK62c (aeb5c M2 on 647360b20) the first folder said lets go of a task and does not say so
kv '        lets = match not_there(cx, db, &p) {' '        lets = match not_there(cx, db, &p).map(|l| l.into_iter().take(0).collect::<Vec<_>>()) {' \
   the_first_folder_said_keeps_what_came_off_it
# RDK62d (aeb5c L4) a writer with a copy off the old folder is not said
kv 'source(cx.store, &writer).is_ok_and(|s| s != owner)' 'source(cx.store, &writer).is_ok_and(|s| s != owner && s.is_empty())' \
   what_is_in_hand_is_ended_or_let_go_of
# RDK62e (18992 L3) what fails after the work came says nothing moved
python3 -I scripts/knife.py crates/aibd/src/dev_flow_move.rs \
   '        No::Git(why) if brought => {' '        No::Git(why) if brought && why.is_empty() => {' \
   --expect-fail a_failure_after_the_work_came_says_it_came \
   -- cargo test -p aibd --locked --lib dev_flow_move::tests::
# RDK62f (afb95 N4) what changed before the folders were held is not asked about again
kv '        if now.about() != agreed {' '        if now.about()["to"] != agreed["to"] {' \
   what_changes_before_the_folders_are_held_brings_nothing
# RDK63 the old claim of a task let go of still counts
kv '            Some(h) => carry::holds(new, hooks, &h, top),' '            Some(h) => carry::holds(new, hooks, &h, top).map(|_| true),' \
   what_is_in_hand_is_ended_or_let_go_of
# RDK64 work merged is left behind with the rest
kv 'Err(why) if p.merged == 0 && stays(&why) => {' 'Err(why) if p.merged < 99 && stays(&why) => {' \
   only_a_project_with_nothing_done_leaves_its_folder_behind
# RDK65 the first folder said may be one the work was not merged into
kv 'if first_after_work && into.as_deref() != Some(to) {' 'if first_after_work && into.as_deref() == Some("") {' \
   what_is_done_goes_along_there_and_back
# RDK66 what came off the folder said first is ended first all the same
kv 'is_ok_and(|s| s == to) {' 'is_ok_and(|s| s == to && s.is_empty()) {' \
   the_first_folder_said_keeps_what_came_off_it
# RDK67 a seat that shares another's folder is a choice
kv '(of.owner == seat && of.folder' '(!of.owner.is_empty() && of.folder' \
   only_a_running_seats_own_folder_is_a_choice
# RDK68 a rollback runs in the folder the project left
python3 -I scripts/knife.py crates/aibd/src/dev_flow_rollback.rs \
   'Ok(now) if same_folder(&now, &t.base) == Some(true) => Ok(()),' 'Ok(_) => Ok(()),' \
   --expect-fail a_rollback_does_not_run_in_the_folder_the_project_left \
   -- cargo test -p aibd --locked --lib dev_flow_rollback::tests::
# RDK69 a copy is made while work goes into the folder it comes off
python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs \
   '    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());' '    let _ = &lock;' --expect-fail a_copy_waits_while_the_folder_is_held \
   -- cargo test -p aibd --locked --lib a_copy_waits_while_the_folder_is_held
