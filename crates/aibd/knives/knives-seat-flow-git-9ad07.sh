#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.1 (3.1 做法 r3 §3 AIB 自己查, §5 工作夾與合回; §7 tests 3, 7, 8, 11, 12): the git
# pieces in crates/aibd/src/seat_worktree.rs: names_between, keep_head (the claim / done heads
# under refs/aibd/dev-flow/<ticket>/), merge_back's expected head. Each knife breaks one
# protection and must turn its own test red (scripts/knife.py: BITES only when the named test is
# among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo root. Picked
# up by the crate-knives job (job rust, the default), as knives-dev-flow-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
ck() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_worktree::tests::; }

# DSG6 (18992 12-11) a merge against its first parent too: the base's files it brought unchanged are listed
ck '        for parent in ids.skip(1) {' \
   '        for parent in ids.skip(0) { // knife' \
   a_merge_commit_brings_only_what_the_seat_made_in_it
# DSG7 merges not read at all: a change the seat made inside a merge is not counted
ck '    for line in merges.lines() {' \
   '    for line in merges.lines().take(0) { // knife' \
   a_merge_commit_brings_only_what_the_seat_made_in_it
# DSG8 (18992 M1) dense-combined: a base change the seat dropped in its merge is not counted
ck '            let parent_diff = ["diff", "--no-renames", "--name-only", "-z", parent, merge];' \
   '            let _ = parent; let parent_diff = ["diff-tree", "--cc", "--no-renames", "--name-only", "--no-commit-id", "-z", merge]; // knife' \
   a_merge_commit_brings_only_what_the_seat_made_in_it
# DSG1 (18992 L1) no ^HEAD: what the seat took in from the author's branch is counted as its work
ck '        range.push("^HEAD");' \
   '    // knife: no ^HEAD' \
   names_between_lists_what_the_seat_committed_and_not_the_base_it_took
# DSG2 (r2 M2) the head passed is not the one merged: what the seat committed since is merged
ck '        (0, _) => Ok(Ok(e.head.to_owned())),' \
   '        (0, _) => Ok(Ok(now.to_owned())),' \
   merge_back_with_the_reviewed_head_merges_that_head_only
# DSG3 (r2 M2) a name is merged, not the sha checked: the copy's hidden ref, which a read of the
# copy fetches again, brings a commit made after the check
ck '    let merge_this: &str = &sha;' \
   '    let merge_this: &str = &format!("{TAKEN_REF}{}", tree.parent().and_then(Path::file_name).and_then(|n| n.to_str()).unwrap_or_default()); // knife' \
   merge_back_with_the_reviewed_head_merges_that_head_only
# DSG4 (r2 M1) git runs in the seat's folder for its head: a .git pointed at the seat's own
# repository is read as if it were the copy
ck $'    let (branch, sha) = clone_head(tree).ok_or(COPY_HEAD_UNREADABLE)?;\n    let have = git(' \
   $'    let (branch, sha) = (String::from("main"), git(tree, hooks, &["rev-parse", "HEAD"])?); // knife\n    let have = git(' \
   a_copy_pointed_elsewhere_cannot_be_checked_and_no_git_runs_in_it
# DSG5 (18992 L1) the claim head is kept nowhere: once the seat drops it, the hand-in cannot be counted
ck '    git(&base_dir, hooks, &["update-ref", &name, &sha]).map_err(CannotCheck::Git)?;' \
   '    let _ = (&base_dir, &name); // knife: kept nowhere' \
   the_claim_head_kept_under_its_ref_still_counts_after_the_seat_rewrote_its_branch
# DSG12 (7.1.2 6.3, 18992 N3) the head now is read through a linked folder of refs
ck '        if std::fs::symlink_metadata(&p).ok()?.file_type().is_symlink() {' \
   '        if false && std::fs::symlink_metadata(&p).ok()?.file_type().is_symlink() {' \
   the_head_now_follows_no_link
# DSG13 (6.3, 18992 N3) the head now is read whatever its size
ck 'pub const HEAD_NOW_MAX: u64 = 4096;' \
   'pub const HEAD_NOW_MAX: u64 = 1 << 20;' \
   the_head_now_is_read_as_plain_files_within_its_bound
# DSG14 (7.1.2 6.1, 18992 N1) the author's HEAD is not what is left out: nothing before the claim
# is listed
ck '    names_between(base_dir, hooks, &head, claim)' \
   '    { let _ = &head; names_between(base_dir, hooks, claim, claim) }' \
   work_committed_before_the_claim_is_listed_and_nothing_else
# DSG15 (afb95 REVIEW 7.1.2 6.1+6.3 L1) the plain open waits: a ref that is a FIFO holds the read
# (the open file's own check cannot bite alone: a FIFO opened without waiting reads empty, a sha of
# none; it is kept for what is swapped in between the look and the open)
ck_ml() { python3 -I scripts/knife.py crates/aibd/src/model_list.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_worktree::tests::; }
ck_ml '        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)' \
      '        .custom_flags(nix::libc::O_NOFOLLOW)' \
      a_ref_that_is_a_fifo_is_not_waited_on

# 3.1 完成單 r1 (§7 8, 11; afb95 N3; 18992 r2 N1): guards with a test and no knife
# DSG16 (§7 8) a head of another shape than 40 hex is counted from: "HEAD" as the claim lists
ck '    if !full_sha(claim) || !full_sha(done) {' \
   '    if !full_sha(done) {' \
   what_cannot_be_checked_says_why_and_lists_nothing
# DSG17 (§7 8, R25) the author's repository is counted in whatever its settings (a filter in its
# config): repo_safe left out of names_between (two lines with $'…', repo_safe's line is in
# three functions: verified by hand)
ck $'    repo_safe(base_dir).map_err(CannotCheck::RepoUnsafe)?;\n    names_brought(base_dir, hooks, done, &[claim], None).map_err(CannotCheck::Git)' \
   $'    let _ = repo_safe(base_dir);\n    names_brought(base_dir, hooks, done, &[claim], None).map_err(CannotCheck::Git)' \
   what_cannot_be_checked_says_why_and_lists_nothing
# DSG18 (§7 11, R34) git runs in the seat's folder on a hand-in, as plain git would: a program the
# seat set in its own copy's settings (core.fsmonitor) runs
ck '    let (base_dir, sha, _) = take_head(tree, hooks).map_err(cannot)?;' \
   '    let (base_dir, sha, _) = take_head(tree, hooks).map_err(cannot)?; let _ = Command::new("git").arg("-C").arg(tree).args(["status", "--porcelain"]).stdin(Stdio::null()).output(); // knife' \
   checking_a_hand_in_runs_no_git_in_the_seats_folder
# DSG19 (afb95 REVIEW 81e770d4f N3) a file over FILE_HAS_MAX (1 MiB) is read whole
ck '    if size.parse::<u64>().map_or(true, |n| n > FILE_HAS_MAX) {' \
   '    if size.parse::<u64>().map_or(true, |n| n > FILE_HAS_MAX * 2) {' \
   a_file_with_mod_tests_is_read_from_the_kept_head
# DSG20 (18992 r2 N1) the file is read at the author's HEAD, not at the head kept for the ticket
ck '    let spec = format!("{head}:{path}");' \
   '    let spec = format!("HEAD:{path}");' \
   a_file_with_mod_tests_is_read_from_the_kept_head
# DSG21 (18992 r2 N1) a path that starts with - is passed on to git, not 沒辦法核 (BadName)
ck "        !path.is_empty() && !path.starts_with('-') &&" \
   "        !path.is_empty() && !path.starts_with('~') &&" \
   a_file_with_mod_tests_is_read_from_the_kept_head

# the guard test that counts aibd's ref writers (sent_trail, 18992 12-11 on 919f34ca9)
ck_st() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib sent_trail::tests::; }
# DSG9 keep_head writes a branch: the guard test sees the name changed
ck_st '    let name = format!("{FLOW_REF}{ticket}/{}", which.word());' \
      '    let name = format!("refs/heads/main{}", &which.word()[..0]); // knife' \
      main_is_reached_through_a_pull_request_only
# DSG10 a ticket may carry a slash or a dot, so {FLOW_REF}{ticket}/ can leave refs/aibd/dev-flow/
ck_st "            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')" \
      "            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-' || b == b'/' || b == b'.')" \
      main_is_reached_through_a_pull_request_only

# DSG11 (18992 L1 on 88ef30b77) the ticket checked only after the ref is written: the guard test reads the order
# (FLOW 6.2.2 §2.7: keep_head takes its head from head_to_keep; the order read is the same)
ck_st $'    if !flow_ticket_ok(ticket) {\n        return Err(CannotCheck::BadName);\n    }\n    let (base_dir, sha) = head_to_keep(tree, hooks, ticket, &which)?;\n    let name = format!("{FLOW_REF}{ticket}/{}", which.word());\n    git(&base_dir, hooks, &["update-ref", &name, &sha]).map_err(CannotCheck::Git)?;\n    Ok(sha)' \
      $'    let (base_dir, sha) = head_to_keep(tree, hooks, ticket, &which)?;\n    let name = format!("{FLOW_REF}{ticket}/{}", which.word());\n    git(&base_dir, hooks, &["update-ref", &name, &sha]).map_err(CannotCheck::Git)?;\n    if !flow_ticket_ok(ticket) {\n        return Err(CannotCheck::BadName);\n    }\n    Ok(sha) // knife: checked after the write' \
      main_is_reached_through_a_pull_request_only

# DSG22 (2.4.5 B r8 §1; afb95 2de0bc92223ea8ad 2) not asked again just before git merges
ck $'    // afb95 2: asked again, a 不對 or a new done said since\n    if let Some(no) = ask(&base_dir)? {' \
   $'    if let Some(no) = ask(&base_dir)?.filter(|_| false) { // knife' \
   a_no_of_the_flow_at_either_time_merges_nothing
# DSG23 (afb95 3) the ref kept for the done is not read
ck '    if kept.0 != 0 || kept.1.trim() != e.head {' \
   '    if false && (kept.0 != 0 || kept.1.trim() != e.head) {' \
   a_head_that_is_not_the_one_kept_or_stands_on_a_changed_history_is_not_merged
# DSG24 (afb95 4) a grafts file of the author's repository is let be
ck '        if std::fs::symlink_metadata(top.join(".git").join(f)).is_ok() {' \
   '        if f == "shallow" && std::fs::symlink_metadata(top.join(".git").join(f)).is_ok() {' \
   a_head_that_is_not_the_one_kept_or_stands_on_a_changed_history_is_not_merged
# DSG25 (afb95 6) the copy is not asked whether it stands on the head passed
ck '        &["merge-base", "--is-ancestor", e.head, now],' \
   '        &["merge-base", "--is-ancestor", e.head, e.head],' \
   a_head_that_is_not_the_one_kept_or_stands_on_a_changed_history_is_not_merged
# DSG26 (afb95 4) a replace object of the author's repository is believed
ck '        ("GIT_NO_REPLACE_OBJECTS".to_owned(), "1".to_owned()),' \
   '        ("AIB_KNIFE".to_owned(), "1".to_owned()),' \
   a_head_that_is_not_the_one_kept_or_stands_on_a_changed_history_is_not_merged
# DSG27 the graph holds what the author's HEAD has too
ck '        let asked = format!("{}\n^{now}\n", there.join("\n"));' \
   '        let asked = format!("{}\n", { let _ = &now; there.join("\n") });' \
   the_graph_is_what_the_authors_head_does_not_hold
# DSG28 (afb95 9d52f6a1001ef43a L4) two at once move the author's HEAD
ck '    let _one = lock.lock().unwrap_or_else(|e| e.into_inner());' \
   '    let _ = &lock; // knife: never taken' \
   a_merge_back_waits_for_the_folder_before_it_reads_it
# DSG-W1 (afb95, 18992, aeb5c on 22b11e414) what is in the way is found, and it merges all the same
ck '    if !lost.is_empty() {' \
   '    if false && !lost.is_empty() {' \
   a_merge_back_never_writes_over_a_file_git_ignores
# DSG-W2 only the path itself is looked at, not what stands where a folder above it goes
ck '            if at == p.len() || !m.is_dir() {' \
   '            if at == p.len() {' \
   a_merge_back_never_writes_over_a_file_git_ignores
# DSG-W3 a folder where a file goes is not looked into
ck '                untracked_under(dir, name, &tracked, &mut found)?;' \
   '                let _ = untracked_under(dir, name, &tracked, &mut Vec::new());' \
   a_merge_back_never_writes_over_a_file_git_ignores
# DSG-W4 no MERGE_HEAD is taken as nothing happened
ck '    !merging(dir) && same().unwrap_or(false)' \
   '    !merging(dir) && same().is_ok()' \
   a_merge_git_did_not_begin_is_told_from_one_left_half
# DSG-W5 the author seat's own merge, not ended, is gone into
ck '    if merging(&base_dir) || tracked_changed(&base_dir, hooks)? {' \
   '    if tracked_changed(&base_dir, hooks)? {' \
   a_merge_git_did_not_begin_is_told_from_one_left_half
# DSG-W6 (afb95 on a3dbec446 L1) the merge taken back may be the author seat's own
ck '        if merging(&base_dir) && !merging_of(&base_dir, &sha) {' \
   '        if merging(&base_dir) && merging_of(&base_dir, &sha) && false {' \
   a_merge_the_author_began_meanwhile_is_left_to_it
# DSG-W7 (afb95 L2, aeb5c L1) git is asked under another name than the merge has
ck '    args.extend(["HEAD", sha]);' \
   '    args.extend([head, sha]);' \
   a_file_put_aside_in_a_conflict_is_written_over_nothing
# DSG-W8 (18992 M1) a name that differs in case only is another file
ck '    Ok(names_z(dir, hooks, &args)?.contains(&real))' \
   '    Ok(names_z(dir, hooks, &args)?.len() > 9)' \
   a_rename_in_case_only_merges_and_a_leading_space_is_kept
# DSG-W9 (afb95 L3) the first name loses the space it begins with
ck '    out.map(|o| nul_names(&o))' \
   '    out.map(|o| nul_names(o.trim()))' \
   a_rename_in_case_only_merges_and_a_leading_space_is_kept
# DSG-W10 (aeb5c M1) any git will do
ck 'nums.next().unwrap_or(0)) >= min' \
   'nums.next().unwrap_or(0)) >= (min.0, 0)' \
   a_git_too_old_is_known_by_its_version
# DSG-W11 another git's lock is merged into
ck '    if stands(&base_dir.join(".git/index.lock"))?.is_some() {' \
   '    if stands(&base_dir.join(".git/index.lock"))?.is_some_and(|m| m.len() > 9) {' \
   a_merge_git_did_not_begin_is_told_from_one_left_half
# DSG0 the control: a change to a comment only must leave every seat_worktree test green (R18)
python3 -I - crates/aibd/src/seat_worktree.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// Which head of a ticket [`keep_head`] keeps."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DSG0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "seat_worktree::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test seat_worktree::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 36
print(f"KNIFE DSG0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
