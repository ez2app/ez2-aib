#!/usr/bin/env bash
# aib-knives: os=unix
# asked to stop with a knife in the tree, aib-knife puts the file back, ends the command's whole tree and exits 2
# (afb95 12-12 M2; 18992). The real program and real signals; the Windows half is the same test there.
# Run from the repo root.
set -eu
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" \
         --expect-fail "$4" -- cargo test -p aib-knife --locked --test stop; }
# ST1-ST2 a signal that is not listened for ends the program with the knife in
kt crates/aib-sys/src/stop.rs '    for s in [SIGINT, SIGTERM, SIGHUP] {' \
  '    for s in [SIGTERM, SIGHUP] { let _ = SIGINT;' \
  a_stop_puts_the_file_back_and_ends_the_tree
kt crates/aib-sys/src/stop.rs '    for s in [SIGINT, SIGTERM, SIGHUP] {' \
  '    for s in [SIGINT, SIGHUP] { let _ = SIGTERM;' \
  a_stop_puts_the_file_back_and_ends_the_tree
# ST3 the command gets no time to put its own file back; ST4 what does not listen is left running
kt crates/aib-sys/src/run_group.rs '    let _ = unsafe { libc::kill(-pgid, libc::SIGTERM) };' \
  '    let _ = unsafe { libc::kill(-pgid, libc::SIGKILL) };' \
  a_stop_puts_the_file_back_and_ends_the_tree
kt crates/aib-sys/src/run_group.rs '    let _ = unsafe { libc::kill(-pgid, libc::SIGKILL) };' \
  '    let _ = unsafe { libc::kill(-pgid, 0) };' \
  a_stop_puts_the_file_back_and_ends_the_tree
# ST5 a stop is a verdict like any other, and the next knife goes in
kt crates/aib-knife/src/runner.rs '    let stop = aib_sys::stop::asked();' \
  '    let stop = aib_sys::stop::asked() && STOPPED.is_empty();' \
  a_stop_puts_the_file_back_and_ends_the_tree
# ST6 --restore looks and puts nothing back
kt crates/aib-knife/src/bin/aib-knife.rs '    match restore(repo) {' \
  '    match Some(repo).filter(|_| false).map_or(Ok(Vec::new()), restore) {' \
  a_hard_kill_is_put_back_by_restore_alone
# ST7 the umask aib-knife was started under is kept (aeb5c 12-12 L4)
kt crates/aib-sys/src/run_group.rs '        libc::umask(0o022);' \
  '        let _ = libc::umask;' \
  a_knifes_command_runs_under_umask_022
