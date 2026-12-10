#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SB (001c4 12-11; DESIGN-host-undo-keep-001c4-1211 r2, afb95's reviews r1 / r2 of it, its code review of f081e51685): a stage push taken
# back, by a person or by itself, touches only the files the package brought; a push put back by itself does
# not stand between a person and the good one before it; cut anywhere, asking again ends it. Each knife must
# turn its own test red.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# SB1 a push put back by itself counts as the last one
k site_push_plan.rs '    rows.iter().rev().find(|r| r.state != "restored")' \
  '    rows.iter().rev().find(|r| r.state != "restored" || true)' \
  site_push_back::tests::a_push_put_back_by_itself_does_not_block_the_undo_of_the_one_before
# SB2 an undone push is passed over too
k site_push_plan.rs '    rows.iter().rev().find(|r| r.state != "restored")' \
  '    rows.iter().rev().find(|r| r.state != "restored" && r.state != "undone")' \
  site_push_back::tests::an_undone_push_still_stands_before_the_earlier_one
# SB3 the good push's keep folder goes when a bad one is put back
k site_push_run.rs '!matches!(r.state.as_str(), "restored" | "needs_recovery");' \
  '!matches!(r.state.as_str(), "needs_recovery");' \
  site_push_back::tests::a_push_put_back_by_itself_does_not_block_the_undo_of_the_one_before
# SB4 …and when a person has to look at the bad one
k site_push_run.rs '!matches!(r.state.as_str(), "restored" | "needs_recovery");' \
  '!matches!(r.state.as_str(), "restored");' \
  site_push_run::tests::u8_root_keeps_only_the_folders_an_undo_or_a_person_can_use
# SB5 an undo over files changed since
k site_push_back.rs '        if blocked || !self.changed(seen).is_empty() {' \
  '        if blocked || (!self.changed(seen).is_empty() && false) {' \
  site_push_back::tests::an_undo_that_cannot_tell_the_files_apart_changes_nothing
# SB6 an undo over a folder where a file goes
k site_push_back.rs '        if blocked || !self.changed(seen).is_empty() {' \
  '        if (blocked && false) || !self.changed(seen).is_empty() {' \
  site_push_back::tests::an_undo_that_cannot_tell_the_files_apart_changes_nothing
# SB7 an undo through a link
k site_push_back.rs $'        if self.linked(seen) {\n            return Err("push_undo_link");' \
  $'        if self.linked(seen) && false {\n            return Err("push_undo_link");' \
  site_push_back::tests::an_undo_that_cannot_tell_the_files_apart_changes_nothing
# SB8 an undo makes a folder again that somebody removed
k site_push_back.rs '        if seen.files.is_none() && self.old.is_some() {' \
  '        if seen.files.is_none() && self.old.is_some() && false {' \
  site_push_back::tests::an_undo_that_cannot_tell_the_files_apart_changes_nothing
# SB9 a link above a file is not seen
k site_push_back.rs $'            if self.rest.get(p).is_some_and(|&k| k != b\'d\') {\n                return Some(Way::Link);' \
  $'            if self.rest.get(p).is_some_and(|&k| k != b\'d\') && false {\n                return Some(Way::Link);' \
  site_push_back::tests::an_undo_that_cannot_tell_the_files_apart_changes_nothing
# SB10 a push onto a link or a folder in the way
k site_push_run.rs '    if paths.any(|f| seen.in_the_way(f).is_some())' \
  '    if paths.any(|f| seen.in_the_way(f).is_some() && false)' \
  site_push_back::tests::an_undo_that_cannot_tell_the_files_apart_changes_nothing
# SB11 the whole old folder kept, so an undo writes over and brings back the plugin's own files
k site_push_run.rs 'save_old(host, job, &replaced, &keep.join(back::OLD_TAR))' \
  'save_old(host, job, &kept.old.iter().flatten().map(|(n, _)| n.clone()).collect::<Vec<_>>(), &keep.join(back::OLD_TAR))' \
  site_push_back::tests::old_files_not_saved_as_listed_stop_the_push
# SB12 every folder of the package taken for one it made
k site_push_run.rs 'pkg.dirs.iter().filter(|d| !seen.has_folder(d));' \
  'pkg.dirs.iter().filter(|d| !seen.has_folder(d) || true);' \
  site_push_back::tests::an_undo_removes_only_the_folders_the_push_made
# SB13 the plugin's own files make an undo fail
k site_push_back.rs $'    pub fn is_back(&self, seen: &Seen) -> bool {\n        !self.linked(seen)' \
  $'    pub fn is_back(&self, seen: &Seen) -> bool {\n        !self.linked(seen) && self.files_left(seen) == 0' \
  site_push_back::tests::an_undo_leaves_the_plugin_s_own_files_as_they_are
# SB14 the added files go before the old ones are back
k site_push_back.rs $'        if !self.replaced().is_empty() {\n            host.put_back(job, &keep.join(OLD_TAR)).ok()?;\n        }\n' \
  $'        host.remove(job, &self.added(), &self.dirs).ok()?;\n        if !self.replaced().is_empty() {\n            host.put_back(job, &keep.join(OLD_TAR)).ok()?;\n        }\n' \
  site_push_run::tests::u1_an_undo_puts_the_old_folder_back_and_marks_the_ledger
# SB15 the site written before the mark is on the disk
k site_push_back.rs $'    put_file(keep, MARK, mark.line().as_bytes()).ok()?;\n' \
  $'    let _ = (MARK, put_file(keep, "knife", mark.line().as_bytes()));\n' \
  site_push_back::tests::an_undo_cut_anywhere_is_ended_by_asking_again
# SB16 files already back taken for changed ones
k site_push_back.rs '.is_some_and(|s| s != pushed && self.old_sum(n).is_none_or(|o| o != s))' \
  '.is_some_and(|s| s != pushed && self.old_sum(n).is_none_or(|o| o != s || true))' \
  site_push_back::tests::an_undo_cut_anywhere_is_ended_by_asking_again
# SB17 a push onto a folder half undone (afb95 L1)
k site_push_run.rs '            Some(false) => return Done::Failed("push_undo_unfinished"),' \
  '            Some(false) if pkg.files.is_empty() => return Done::Failed("push_undo_unfinished"),' \
  site_push_back::tests::an_undo_cut_anywhere_is_ended_by_asking_again
# SB18 …and none even when the undo cannot go on (the other way)
k site_push_back.rs '    there(&keep.join(MARK)).then(|| there(&keep.join(REFUSED)))' \
  '    there(&keep.join(MARK)).then(|| there(&keep.join(REFUSED)) && false)' \
  site_push_back::tests::a_half_undone_folder_takes_a_push_only_once_the_undo_is_refused
# SB19 refused once, begun again: the push goes on over the half
k site_push_back.rs $'    if there(&keep.join(REFUSED)) {\n        std::fs' \
  $'    if there(&keep.join(REFUSED)) && false {\n        std::fs' \
  site_push_back::tests::a_half_undone_folder_takes_a_push_only_once_the_undo_is_refused
# SB20 root's result does not say the old files are mixed
k site_push_run.rs '        if mixed {' \
  '        if mixed && false {' \
  site_push_back::tests::a_half_undone_folder_takes_a_push_only_once_the_undo_is_refused
# SB21 a home page the undo broke is undone
k site_push_run.rs '    if before.home_ok && !home_ok {' \
  '    if before.home_ok && !home_ok && false {' \
  site_push_back::tests::a_home_page_the_undo_broke_needs_a_person_and_one_broken_before_does_not
# SB22 a home page broken before stops the undo (the other way)
k site_push_run.rs '    if before.home_ok && !home_ok {' \
  '    if (before.home_ok || true) && !home_ok {' \
  site_push_back::tests::a_home_page_the_undo_broke_needs_a_person_and_one_broken_before_does_not
# SB23 asked again after a cut, the half-way home page taken for how it was
k site_push_back.rs '        return Mark::read(keep);' \
  '        return Mark::read(keep).map(|_| mark);' \
  site_push_back::tests::a_home_page_the_undo_broke_needs_a_person_and_one_broken_before_does_not
# SB24 push-recheck lets go of a site whose home page is broken
k site_push_back.rs '    if home_ok && !matches!(host.health(job), Ok(Health::Ok)) {' \
  '    if home_ok && !matches!(host.health(job), Ok(Health::Ok)) && false {' \
  site_push_back::tests::a_home_page_the_undo_broke_needs_a_person_and_one_broken_before_does_not
# SB25 root's tar not compared with what was asked for (afb95 L2)
k site_push_back.rs '        .is_ok_and(|out| out == want.as_bytes())' \
  '        .is_ok_and(|out| out == want.as_bytes() || true)' \
  site_push_back::tests::old_files_not_saved_as_listed_stop_the_push
# SB26 a file changed while the tar was made
k site_push_back.rs '.all(|n| now.sum(n) == kept.old_sum(n).map(String::as_str))' \
  '.all(|n| now.sum(n) == kept.old_sum(n).map(String::as_str) || true)' \
  site_push_back::tests::old_files_not_saved_as_listed_stop_the_push
# SB27 changed files of the package written over and not kept
k site_push_back.rs '    let after = (!changed.is_empty()).then(|| {' \
  '    let after = (!changed.is_empty() && false).then(|| {' \
  site_push_back::tests::a_push_put_back_by_itself_leaves_the_plugin_s_files_and_keeps_changed_ones
# SB28 a site that broke keeps the added files that changed
k site_push_back.rs '    kept.back(host, job, keep, &seen, true)?;' \
  '    kept.back(host, job, keep, &seen, false)?;' \
  site_push_back::tests::a_push_put_back_by_itself_leaves_the_plugin_s_files_and_keeps_changed_ones
# SB29 a broken site put back through a link
k site_push_back.rs '    if kept.linked(&seen) {' \
  '    if kept.linked(&seen) && false {' \
  site_push_back::tests::a_push_put_back_by_itself_leaves_the_plugin_s_files_and_keeps_changed_ones
# SB30 a ledger that cannot be written stops the way back (afb95 N)
k site_push_run.rs '    let Some(after) = back::restore(host, job, &dir, &keep, &kept, active) else {' \
  '    let Some(after) = said.then(|| back::restore(host, job, &dir, &keep, &kept, active)).flatten() else {' \
  site_push_back::tests::a_ledger_that_cannot_be_written_does_not_stop_the_way_back
# SB31 the ledger says nothing until the files are back
k site_push_run.rs $'    let said = ledger_add(&dir, &ledger("needs_recovery")).is_ok();\n    let Some(after) = back::restore(host, job, &dir, &keep, &kept, active) else {' \
  $'    let after = back::restore(host, job, &dir, &keep, &kept, active);\n    let said = ledger_add(&dir, &ledger("needs_recovery")).is_ok();\n    let Some(after) = after else {' \
  site_push_back::tests::a_restore_cut_anywhere_is_found_by_recheck
# SB32 push-recheck lets go of files that are not back
k site_push_back.rs '    if !kept.is_back(&seen) {' \
  '    if !kept.is_back(&seen) && false {' \
  site_push_back::tests::a_restore_cut_anywhere_is_found_by_recheck
# SB33 push-recheck says done of a push that waits for nobody
k site_push_back.rs '            0 => Err("nothing of that push is waiting for a person"),' \
  '            0 if row.state.is_empty() => Err("nothing of that push is waiting for a person"),' \
  site_push_back::tests::recheck_only_reads_the_site_and_needs_the_mark_the_files_and_the_row
# SB34 any bytes taken for root's mark
k site_push_back.rs '            .find(|m| m.line().as_bytes() == t)' \
  '            .find(|m| m.line().as_bytes() == t || !t.is_empty())' \
  site_push_back::tests::recheck_only_reads_the_site_and_needs_the_mark_the_files_and_the_row
# SB35 the remove step takes a folder with what is in it
k site_push_host.rs 'rm -f -- "$f" || exit 255;' \
  'rm -rf -- "$f" || exit 255;' \
  site_push_host::tests::w4_every_step_runs_as_the_site_user_with_both_environments_emptied
# SB36 the ledger put right, the gate still holds the site
k site_push_back.rs $'    prune(&dir);\n    close(ops, &job.code).ok_or(NOT_CLOSED)?;' \
  $'    prune(&dir);\n    let _ = ops;' \
  site_push_back::tests::recheck_lets_the_gate_take_the_site_again
# SB37 the operation of a killed worker stays open
k site_push_back.rs 'Some("running" | "needs_recovery"));' \
  'Some("needs_recovery"));' \
  site_push_back::tests::recheck_closes_the_operation_of_a_killed_worker_and_no_other
# SB38 another action that needs a person is closed with it
k site_push_back.rs 'matches!(action.as_str(), "push" | "push-undo")' \
  '(matches!(action.as_str(), "push" | "push-undo") || true)' \
  site_push_back::tests::recheck_closes_the_operation_of_a_killed_worker_and_no_other
# SB39 an earlier cut push is passed over
k site_push_back.rs '        if other.is_some_and(|n| !rows.iter().any(|r| r.push_id == n)) {' \
  '        if other.is_some_and(|n| !rows.iter().any(|r| r.push_id == n)) && false {' \
  site_push_back::tests::recheck_closes_the_operation_of_a_killed_worker_and_no_other
# SB40 push-recheck leaves a cut push half new (afb95 L1 on f081e51685)
k site_push_back.rs '    restore(host, job, dir, keep, &kept, active).ok_or(NOT_BACK)?;' \
  '    None::<Option<bool>>.filter(|_| restore(host, job, dir, keep, &kept, active).is_some()).ok_or(NOT_BACK)?;' \
  site_push_back::tests::a_restore_cut_anywhere_is_found_by_recheck
# SB41 push-recheck writes over a person's undo (the other way)
k site_push_back.rs '        Some(m) if m.undo => is_over(host, &job, &keep, m.home_ok)?,' \
  '        Some(m) if m.undo && false => is_over(host, &job, &keep, m.home_ok)?,' \
  site_push_back::tests::recheck_only_reads_the_site_and_needs_the_mark_the_files_and_the_row
# SB42 what a push kept taken without its old files (the other way)
k site_push_back.rs '        if !kept.replaced().is_empty() && !tar.is_ok_and(|m| m.is_file()) {' \
  '        if !kept.replaced().is_empty() && !tar.is_ok_and(|m| m.is_file()) && false {' \
  site_push_back::tests::a_cut_push_without_its_old_files_is_left_to_a_person
# SB43 a mark that does not read taken for none (the other way)
k site_push_back.rs '        true => Some(Mark::read(&keep).ok_or("no mark of an undo or a restore")?),' \
  '        true => Mark::read(&keep),' \
  site_push_back::tests::recheck_only_reads_the_site_and_needs_the_mark_the_files_and_the_row
