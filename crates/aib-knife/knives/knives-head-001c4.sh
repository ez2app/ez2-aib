#!/usr/bin/env bash
# aib-knives: os=unix   # HF8 bites the link test, which is cfg(unix); the rest run anywhere
# aib-knife --head-file (r45, 001c4 12-17, 9ad07 (b)): the head shipped must be the commit asked
# for; a head file not there, too big or not in form is a no; a worktree run is a no; both the
# one-script form and `aib-knife run` stop with HEAD-STOP (exit 4) before anything runs.
# Each knife breaks one of those and must turn its own test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
hu() { python3 -I scripts/knife.py crates/aib-knife/src/head.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib "head::tests::$3"; }
hb() { python3 -I scripts/knife.py crates/aib-knife/src/bin/aib-knife.rs "$1" "$2" \
         --expect-fail a_run_on_a_head_not_shipped_or_without_a_good_head_file_runs_nothing \
         -- cargo test -p aib-knife --locked --test head; }
# HF0 control: a comment changes, both head tests stay green
cargo run -q --locked -p aib-xtask -- knife-control --name HF0 \
  --mark crates/aib-knife/src/head.rs '/// The smallest commit prefix a head file may name.' \
  --run 'test head::tests::=2' \
  -- cargo test -p aib-knife --locked --lib head::tests
# HF1 another head is taken as the one shipped
hu '    if !c.starts_with(&head.to_ascii_lowercase()) {' \
   '    if !c.starts_with(&head.to_ascii_lowercase()) && c.is_empty() { // knife' \
  the_head_file_must_name_the_commit_run
# HF2 a short prefix (8 hex) is taken as a head
hu '    if head.len() < HEAD_PREFIX_MIN || !head.chars().all(|c| c.is_ascii_hexdigit()) {' \
   '    if head.len() < HEAD_PREFIX_MIN.min(4) || !head.chars().all(|c| c.is_ascii_hexdigit()) { // knife' \
  the_head_file_must_name_the_commit_run
# HF3 a head file far too big is read as one
hu '    if !meta.is_file() || meta.len() > HEAD_FILE_MAX {' \
   '    if !meta.is_file() || meta.len() > HEAD_FILE_MAX * 100 { // knife' \
  a_head_file_not_read_or_a_worktree_run_is_refused
# HF4 a worktree run passes the head check
hu '        return Err("--head-file needs --from-commit (a worktree is no one head)".into());' \
   '        return Ok(String::new()); // knife' \
  a_head_file_not_read_or_a_worktree_run_is_refused
# HF5 a refused head still lets the run go on (both forms)
hb '            Some(ExitCode::from(4))' '            Some(ExitCode::from(4)).filter(|_| false) // knife'
# HF6 `aib-knife run` never asks the head file
hb '    if let Some(stop) = head_gate(&repo, &head_at, &src) {' \
   '    if let Some(stop) = head_gate(&repo, &head_at.clone().filter(|_| false), &src) { // knife'
# HF7 the one-script form never asks the head file
hb '    if let Some(stop) = head_gate(&repo, &head_file, &src) {' \
   '    if let Some(stop) = head_gate(&repo, &head_file.clone().filter(|_| false), &src) { // knife'
# HF8 a link is followed to the file it points at (afb95 N1)
hu '    if meta.file_type().is_symlink() {' '    if meta.file_type().is_symlink() && meta.len() > u64::MAX - 1 { // knife' \
  a_head_file_not_read_or_a_worktree_run_is_refused
# HF9 a commit that starts with - goes to git as a flag (afb95 N2)
hu "    if asked.is_empty() || asked.starts_with('-') {" "    if asked.is_empty() { // knife" \
  a_head_file_not_read_or_a_worktree_run_is_refused
