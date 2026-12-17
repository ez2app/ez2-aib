#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# ACR18 (18992 12-18; afb95 REVIEW-r45-crlf-code-d42622ece1 L1, M1 a): on Windows aibd's git
# carries the person's core.autocrlf (ACR17, the one read seeing the machine's setting, is a
# measure on andywin: the system file is found from git's own place, not the environment).
# Each knife, put in, must turn its own test red. Run from the repo root.
set -eo pipefail
aw() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_worktree::tests::$3"; }
# ACR18 Windows asks nothing (as macOS / Linux)
aw '    let eol = if cfg!(windows) {' '    let eol = if cfg!(not(windows)) {' \
   on_windows_aibds_git_carries_the_persons_word
