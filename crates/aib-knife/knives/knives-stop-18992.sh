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
# ST7 a command's umask is not 022 (aeb5c 12-12 L4)
kt crates/aib-sys/src/run_group.rs '        libc::umask(0o022);' \
  '        libc::umask(0o077); // knife' \
  a_knifes_command_runs_under_umask_022
# ST8 what the command left running in its tree is waited for (afb95 12-12 5330ea214e L1)
python3 -I scripts/knife.py crates/aib-sys/src/run_group.rs '        if exited(pid)? {' \
  '        if exited(pid)? { let kill_group = |_: u32| ();' \
  --expect-fail what_a_command_leaves_in_its_tree_is_ended_with_it -- cargo test -p aib-sys --locked --lib run_group::
# ST9 output held open from outside the tree: the time limit does not count; ST10 a stop is not heard
python3 -I scripts/knife.py crates/aib-sys/src/run_group.rs '        if Instant::now() >= end {' \
  '        if Instant::now() >= end && run.timed_out {' \
  --expect-fail output_held_open_from_outside_the_tree_ends_at_the_limit -- cargo test -p aib-sys --locked --lib run_group::
kt crates/aib-sys/src/run_group.rs '    read_until(run, streams, deadline, crate::stop::asked)' \
  '    read_until(run, streams, deadline, || crate::stop::asked() && false)' \
  a_stop_is_heard_while_a_left_child_holds_the_output
# ST11 a knife the command took out again is judged all the same, in place; ST12 in a root of its own (L3)
kr() { python3 -I scripts/knife.py crates/aib-knife/src/runner.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib runner::; }
kr '            Place::Here(_, j) => (!j.put_back()?.is_empty(), true),' \
  '            Place::Here(_, j) => (!j.put_back()?.is_empty() || true, true),' \
  a_knife_the_command_put_back_is_no_bite
kr '                let held = fs::read(&target_path).is_ok_and(|b| b == mutated.as_bytes());' \
  '                let held = fs::read(&target_path).is_ok_and(|b| b == mutated.as_bytes()) || true;' \
  a_knife_the_command_put_back_is_no_bite
# ST13 a note that does not read is refused and not said where it is (N2)
kr '        let files = read_note(&note).map_err(|e| self.with_note(&e))?;' \
  '        let files = read_note(&note)?;' \
  a_note_is_read_whole_before_the_first_file_is_written
# ST14 a program that is not here leaves its knives out of the count (aeb5c 12-12 5330ea214e L1)
kr '                    g.not_run += 1; // not here' \
  '                    g.not_run += 0;' \
  a_program_not_here_is_each_knifes_not_run
# ST15 a number that is no child of ours is called ended, and its group is killed (afb95 12-12 0f85f94c7d N1)
python3 -I scripts/knife.py crates/aib-sys/src/run_group.rs '        return Err(std::io::Error::last_os_error());' \
  '        return Ok(true);' \
  --expect-fail a_pid_not_our_child_is_not_called_ended -- cargo test -p aib-sys --locked --lib run_group::
# ST16 the lock goes only when every copy of it is closed, so the next run can be refused (macOS 12-13)
kr '        let _ = self.lock.unlock();' \
  '        let _ = &self.lock;' \
  the_lock_goes_with_the_run
