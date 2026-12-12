#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 乙段 6.3, the cleanup after a merge (做法 r2; aeb5c r1/r2, afb95 r1/r2):
# crates/aibd/src/dev_flow_afterclean.rs, its acts in crates/aibd/src/dev_flow_queue.rs, the rules
# of crates/aib-store/src/flow.rs it answers with (dev-flow.sqlite version 16), its timer in
# crates/aibd/src/timers.rs and the page apps/web/dist/dev-flow-afterclean.js. Each knife breaks
# one protection and must turn its own test red (scripts/knife.py: BITES only when the named test
# is among the failed); the DAC number in a test's comment is the test's. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_afterclean.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_afterclean::tests::; }
kq() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_queue.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_queue::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }

# DAC1 (DAC-1, aeb5c L2) a tracked file is listed as left over
ka '            } else if !known.contains(&r) {' \
   '            } else if !known.contains(&r) || r.starts_with('"'"'a'"'"') {' \
   the_left_over_is_the_done_minus_the_claim
# DAC2 (DAC-1, §1) what the claim had is not taken away
ka '    for e in done.files.iter().filter(|e| !had.contains(e.path.as_str())) {' \
   '    for e in done.files.iter().filter(|e| had.len() < usize::MAX || !had.contains(e.path.as_str())) {' \
   the_left_over_is_the_done_minus_the_claim
# DAC3 (DAC-1, §1) what the AI did not report is marked as reported
ka $'            sha: None,\n            mark: (if said.is_some() { SEEN } else { AI_MISSED }).to_owned(),' \
   $'            sha: None,\n            mark: (if said.is_some() { SEEN } else { SEEN }).to_owned(),' \
   the_left_over_is_the_done_minus_the_claim
# DAC4 (DAC-1, R24) what only the AI says carries no reason it is not cleaned
ka '            why: Some(WHY_AI_SAID.to_owned()),' \
   '            why: None,' \
   the_left_over_is_the_done_minus_the_claim
# DAC5 (DAC-2) a path that climbs out of the copy is taken
ka '        .any(|x| x.is_empty() || *x == "." || *x == "..")' \
   '        .any(|x| x.is_empty() || *x == ".")' \
   extra_left_outside_the_copy_or_another_seats_branch_is_out_of_scope
# DAC6 (DAC-2, afb95 L1) a path through a link is taken
ka '            Ok(md) if md.file_type().is_symlink() && i + 1 < parts.len() => return None,' \
   '            Ok(md) if md.file_type().is_symlink() && i + 1 < parts.len() && i > 99 => return None,' \
   extra_left_outside_the_copy_or_another_seats_branch_is_out_of_scope
# DAC7 (DAC-2) another seat's branch is taken
ka '                if !branch_ok(b) || !own_branch(tree, b) || !after {' \
   '                if !branch_ok(b) || !after {' \
   extra_left_outside_the_copy_or_another_seats_branch_is_out_of_scope
# DAC8 (DAC-2) a why past 300 characters is taken
ka '    (1..=WHY_MAX).contains(&n) && !s.chars().any(char::is_control)' \
   '    (1..=WHY_MAX * 2).contains(&n) && !s.chars().any(char::is_control)' \
   extra_left_outside_the_copy_or_another_seats_branch_is_out_of_scope
# DAC9 (DAC-3, afb95 r2 N3) a split index is read as whole
ka '        if sig == b"link" || sig == b"sdir" {' \
   '        if sig == b"sdir" {' \
   a_broken_index_is_cannot_check_never_a_panic
# DAC10 (DAC-3) an extended entry is read in a version 2 index
ka '            if ver < 3 {' \
   '            if ver < 2 {' \
   a_broken_index_is_cannot_check_never_a_panic
# DAC11 (DAC-3) a version 4 name strips more than the one before had
ka '            let keep = prev.len().checked_sub(strip).ok_or(Cannot::Index)?;' \
   '            let keep = prev.len().saturating_sub(strip);' \
   a_broken_index_is_cannot_check_never_a_panic
# DAC12 (DAC-4, R25) an index file not read is taken as no index
ka '    match read_dot(&dot, "index", INDEX_MAX, Cannot::Index)? {' \
   '    match read_dot(&dot, "index", INDEX_MAX, Cannot::Index).unwrap_or(None) {' \
   a_copy_whose_index_file_is_broken_lists_nothing
# DAC13 (DAC-5, aeb5c r2 N1) an includeIf is read past
ka '            if sect == "include" || sect == "includeif" {' \
   '            if sect == "include" {' \
   a_config_with_include_is_cannot_check
# DAC14 (DAC-5) a header with a key after it is read past
ka '            if !(rest.is_empty() || rest.starts_with('"'"'#'"'"') || rest.starts_with('"'"';'"'"')) {' \
   '            if !(rest.is_empty() || !rest.is_empty() || rest.starts_with('"'"';'"'"')) {' \
   a_config_with_include_is_cannot_check
# DAC15 (DAC-5) a SHA-256 copy's index is read as SHA-1
ka '        if config_says(&text, "extensions", "objectformat").is_some_and(|v| v != "sha1") {' \
   '        if config_says(&text, "extensions", "objectformat").is_some_and(|v| v == "sha1") {' \
   a_config_with_include_is_cannot_check
# DAC16 (DAC-6, §2) the list is due at the accept, not 24 hours after
ka '    Some(m.max(a.saturating_add(WATCH_MS)))' \
   '    Some(m.max(a))' \
   due_is_merged_accepted_and_24_hours_after
# DAC17 (DAC-6, R13) a timer runs with nothing waiting
ka $'        None => Next::Stop,\n        Some(at) if at <= now' \
   $'        None => Next::Wait(WATCH_MS),\n        Some(at) if at <= now' \
   due_is_merged_accepted_and_24_hours_after
# DAC18 (DAC-7, afb95 r2 N2) a branch whose head moved is deleted
ka '        Some(_) => return Some(WHY_HEAD_MOVED),' \
   '        Some(_) => {}' \
   a_branch_is_held_by_each_rule
# DAC19 (DAC-7, aeb5c N1) a branch not on the 主線 is deleted
ka '        Ok(false) => return Some(WHY_NOT_ANCESTOR),' \
   '        Ok(false) => {}' \
   a_branch_is_held_by_each_rule
# DAC20 (DAC-7, R25) git not answering lets the branch go
ka $'        Err(_) => return Some(WHY_CANNOT_CHECK),\n    }\n    let Ok(using) = using else {' \
   $'        Err(_) => {}\n    }\n    let Ok(using) = using else {' \
   a_branch_is_held_by_each_rule
# DAC21 (DAC-7, aeb5c M1 a) a branch a copy is on is deleted
ka '    if using.copies_on.contains(branch) {' \
   '    if using.copies_on.contains(branch) && branch.is_empty() {' \
   a_branch_is_held_by_each_rule
# DAC22 (DAC-7, a) a branch the author's worktree is on is deleted
ka '        Ok(on) if on.contains(branch) => return Some(WHY_AUTHOR_ON_IT),' \
   '        Ok(on) if on.contains(branch) && branch.is_empty() => return Some(WHY_AUTHOR_ON_IT),' \
   a_branch_is_held_by_each_rule
# DAC23 (DAC-7, b) a branch of a seat with work open is deleted
ka '    if using.working.contains(seat) {' \
   '    if using.working.contains(seat) && seat.is_empty() {' \
   a_branch_is_held_by_each_rule
# DAC24 (DAC-7, c) a branch the copy's own settings follow is deleted
ka '        Ok(up) if up.contains(branch) => return Some(WHY_UPSTREAM),' \
   '        Ok(up) if up.contains(branch) && branch.is_empty() => return Some(WHY_UPSTREAM),' \
   a_branch_is_held_by_each_rule
# DAC25 (DAC-7, c) a branch the author's settings follow is deleted
ka '        Ok(up) if up.contains(branch) => Some(WHY_UPSTREAM),' \
   '        Ok(up) if up.contains(branch) && branch.is_empty() => Some(WHY_UPSTREAM),' \
   a_branch_is_held_by_each_rule
# DAC26 (DAC-7, R34) the author's repository is not checked again
ka '    if crate::seat_worktree::repo_safe(&base).is_err() {' \
   '    if crate::seat_worktree::repo_safe(&base).is_err() && base.as_os_str().is_empty() {' \
   a_branch_is_held_by_each_rule
# DAC27 (DAC-8, aeb5c r2 L3) a branch in packed-refs is deleted here
ka '        Ok(p) if p.contains_key(branch) => return Err(WHY_PACKED),' \
   '        Ok(p) if p.contains_key(branch) && branch.is_empty() => return Err(WHY_PACKED),' \
   a_branch_in_packed_refs_or_moved_is_never_deleted
# DAC28 (DAC-8, afb95 r2 N2) a loose ref naming another head is unlinked
ka '            Some(s) if s == sha => {}' \
   '            Some(s) if s == sha || !s.is_empty() => {}' \
   a_branch_in_packed_refs_or_moved_is_never_deleted
# DAC29 (DAC-11, afb95 r2 N1) a move replaces what is at the new name
ka '        linkat(from, src.as_c_str(), to, dst.as_c_str(), AtFlags::empty())?;' \
   $'        let _ = unlinkat(to, dst.as_c_str(), UnlinkatFlags::NoRemoveDir);\n        linkat(from, src.as_c_str(), to, dst.as_c_str(), AtFlags::empty())?;' \
   a_restore_never_replaces_and_goes_to_the_top_past_a_link
# DAC30 (DAC-9, afb95 L1) a way down climbs out with ..
ka '            step_ok(p)?;' \
   '            let _ = step_ok(p);' \
   a_file_goes_to_the_trash_under_aibds_name_and_never_replaces
# DAC31 (DAC-10, afb95 L1) a link on the way is followed
ka '        OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC' \
   '        OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_CLOEXEC' \
   a_link_on_the_way_moves_nothing
# DAC32 (DAC-11) a restore past a link tries the old name at the copy's top
ka '        if !at_top {' \
   '        if at_top || !at_top {' \
   a_restore_never_replaces_and_goes_to_the_top_past_a_link
# DAC33 (DAC-12, R34) git runs in the author's repository without repo_safe first
ka $'        crate::seat_worktree::repo_safe(base)?;\n        let args = ["worktree", "list", "--porcelain"];' \
   $'        let args = ["worktree", "list", "--porcelain"];' \
   git_runs_only_in_the_author_repository
# DAC34 (DAC-14, R2 R15) the page reads on a timer
python3 -I scripts/knife.py apps/web/dist/dev-flow-afterclean.js \
   "  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   "  setInterval(load, 5000); document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   --expect-fail the_page_reads_on_events_and_confirms_in_two_steps \
   -- cargo test -p aibd --locked --lib dev_flow_afterclean::tests::
# DAC35 (DAC-14, R24) the page cleans on the first press
python3 -I scripts/knife.py apps/web/dist/dev-flow-afterclean.js \
   "    else if (S.sure === l.list_id) {" \
   "    else if (S.sure === l.list_id || !S.sure) {" \
   --expect-fail the_page_reads_on_events_and_confirms_in_two_steps \
   -- cargo test -p aibd --locked --lib dev_flow_afterclean::tests::

# DAC36 (DAC-13, §2) a seat's token makes the after-merge lists
kq $'        (QueueAct::AfterList | QueueAct::AfterRestore, By::Seat(_)) => Err(forbidden(\n            "page_only",\n            "the after-merge cleanup is the built-in page\'s",\n        )),' \
   '        (QueueAct::AfterList | QueueAct::AfterRestore, By::Seat(k)) => crate::dev_flow_afterclean::list_answer(&q.db, None, k, body, now),' \
   the_after_merge_acts_are_the_pages_only

# DAC37 (DAC-S1) a version 14 file is not brought to the clean-due version
ks '    if from < V_CLEAN_DUE {' \
   '    if from < V_CLEAN_DUE && from < 0 {' \
   a_version_14_file_comes_to_the_clean_due_version_with_every_table
# DAC38 (DAC-S2) a list is confirmed twice
ks '            if used.is_some() {' \
   '            if used.is_some() && list.is_empty() {' \
   a_list_is_confirmed_once_and_a_trash_row_ends_once
# DAC39 (DAC-S2) a trash row ends twice
ks '            if ended.is_some() {' \
   '            if ended.is_some() && end.row.is_empty() {' \
   a_list_is_confirmed_once_and_a_trash_row_ends_once
# DAC40 (DAC-S3, §2) an item handed in again after its 對 stands accepted
ks '        if !done_in(&c, item)? {' \
   '        if !done_in(&c, item)? && item.is_empty() {' \
   accepted_at_is_none_until_the_person_says_ok

# DAC41 (R2, R13, ADR 0005) the after-merge timer is not registered
python3 -I scripts/knife.py crates/aibd/src/timers.rs \
   $'    &DEV_FLOW_SUMMARY_WAIT,\n    &DEV_FLOW_CLEAN_DUE,\n' \
   $'    &DEV_FLOW_SUMMARY_WAIT,\n' \
   --expect-fail timers_every_declared_timer_is_registered \
   -- cargo test -p aibd --locked --lib timers::tests::

# DAC42 (DAC-15, afb95 L1, R25) a confirm not written leaves its files in the trash
ka '                            back.moved.push((name.clone(), e.name.clone()));' \
   '                            back.moved.truncate(n as usize);' \
   a_confirm_not_written_puts_its_files_back
# DAC43 (DAC-15) a confirm written puts its files back all the same
ka '    back.moved.clear();' \
   '    back.moved.truncate(entries.len());' \
   a_confirm_not_written_puts_its_files_back
# DAC44 (DAC-16, afb95 N3) a file is put back into a copy made anew
ka $'    if !same {\n        return Err(conflict(' \
   $'    if !same && f.id.is_empty() {\n        return Err(conflict(' \
   a_file_is_not_put_back_into_another_copy
# DAC45 (DAC-17, afb95 N1) a tracked file under another letter case is cleaned
ka '        let small = names.iter().map(|k| k.to_lowercase()).collect();' \
   '        let small = names.iter().cloned().collect();' \
   a_tracked_name_written_another_way_is_not_cleaned
# DAC46 (DAC-17, afb95 N1, R25) a name with a combining mark is cleaned
ka '    if rel.chars().any(marks) {' \
   '    if rel.is_empty() && rel.chars().any(marks) {' \
   a_tracked_name_written_another_way_is_not_cleaned

# DAC47 (DAC-18, Andy 12-12) a Windows path the AI names is read as one odd name
ka '    p.strip_prefix(r"\\?\").unwrap_or(p).replace('"'"'\\'"'"', "/")' \
   '    p.strip_prefix(r"\\?\").unwrap_or(p).to_owned()' \
   a_windows_path_is_read_as_the_copys_own
# DAC48 (WH1) a Windows name with a stream or a drive is taken as a file's own name
python3 -I scripts/knife.py crates/aib-sys/src/winhold.rs \
   "            .any(|c| c < ' ' || matches!(c, '<' | '>' | ':' | '\"' | '/' | '\\\\' | '|' | '?' | '*'))" \
   "            .any(|c| c < ' ' || matches!(c, '<' | '>' | '\"' | '/' | '\\\\' | '|' | '?' | '*'))" \
   --expect-fail a_name_names_itself_only \
   -- cargo test -p aib-sys --locked --lib winhold::tests::

# DAC0 the control: a change to a comment only must leave every after-merge test green (R18)
python3 -I - crates/aibd/src/dev_flow_afterclean.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// What one sweep did."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DAC0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    runs = []
    for suite in ("dev_flow_afterclean::tests::", "dev_flow_queue::tests::"):
        runs.append(subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", suite],
                                   capture_output=True, text=True))
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = "".join(p.stdout + p.stderr for p in runs)
ran = sum(1 for ln in out.splitlines()
          if ln.startswith(("test dev_flow_afterclean::tests::", "test dev_flow_queue::tests::"))
          and ln.rstrip().endswith("ok"))
ok = all(p.returncode == 0 for p in runs) and ran >= 20
print(f"KNIFE DAC0 control: {'GREEN' if ok else 'RED'} rcs={[p.returncode for p in runs]} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
