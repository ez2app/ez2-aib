#!/usr/bin/env bash
# aib-knives: os=unix   # the reaper tests are cfg(target_os = "linux"); elsewhere this file skips itself (no os=linux header value); only a Linux receipt's BITES count (3e53b)
# 3e53b RULING-linux-stop-unconfirmed + REVIEW-subreaper r1 乙: each Linux seat's root is aibd's reaper.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
if [ "$(uname -s)" != Linux ]; then echo "SKIP linux-reaper: not Linux"; exit 0; fi
lr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test linux_reaper "$4"; }
ll() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
# LR1 the reaper never sets itself the subreaper
lr crates/aibd/src/platform/reaper.rs \
   '    let set = prctl::set_child_subreaper(true).map_err(|_| ());' \
   '    let set = prctl::set_child_subreaper(false).map_err(|_| ()); // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
# LR2 on without the read-back
ll crates/aibd/src/platform/reaper.rs \
   '    matches!((set, got), (Ok(()), Ok(true)))' \
   '    { let _ = got; set.is_ok() } // knife' \
   on_only_when_set_and_read_back_as_one
# LR3 the reaper waits for the seat only, not what it adopted
lr crates/aibd/src/platform/reaper.rs \
   '        match waitpid(None, None) {' \
   '        match waitpid(root, None) { // knife' \
   an_orphan_ending_while_the_seat_runs_is_reaped_within_a_second
# LR4 the reaper leaves when the seat ends, its adopted ones still running
lr crates/aibd/src/platform/reaper.rs \
   '                end = Some(s);' \
   '                end = Some(s); break; // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
# LR5 a seat ended by a signal is reported as an exit code
lr crates/aibd/src/platform/reaper.rs \
   'format!("exited {pid} {start} sig {}", *sig as i32),' \
   'format!("exited {pid} {start} code {}", *sig as i32), // knife' \
   the_seats_exit_code_and_signal_come_through_the_reaper
# LR6 a reaper stop still reads as lineage_unavailable (the third state ignored)
lr crates/aibd/src/platform/tree.rs \
   '                && !(self.lineage_not_needed && reaper_kept))' \
   '                && !(self.lineage_not_needed && reaper_kept && false)) // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
# LR7 C1: the seat's end waits for the reaper's
lr crates/aibd/src/platform/reaper.rs \
   '                (self.on_exit)(end);' \
   '                let _ = (&self.on_exit, end); // knife' \
   the_seats_end_is_known_at_once_while_the_reaper_stays
# LR8 C4: a reaper the seat killed is taken as kept
lr crates/aibd/src/platform/tree.rs \
   '        start.is_some_and(|s| running_now(self.root, s)) || r.done(Duration::from_millis(500))' \
   '        true || start.is_some_and(|s| running_now(self.root, s)) || r.done(Duration::from_millis(500)) // knife' \
   a_seat_that_killed_its_reaper_is_never_observed_clean
# LR9 C5: an exited line is believed while the seat runs
# (the seat can no longer write the pipe, r2c: the unit test names a running seat instead)
ll crates/aibd/src/platform/reaper.rs \
   '            if pid == seat_pid && seat_gone(stat_of(pid), start) {' \
   '            if pid == seat_pid && (seat_gone(stat_of(pid), start) || true) { // knife' \
   only_the_first_line_says_on_and_only_the_seat_aibd_read_can_end
# LR10 r2b M1: the reaper stays dumpable, its pipe open to the seat through /proc
lr crates/aibd/src/platform/reaper.rs \
   '    let hidden = prctl::set_dumpable(false).map_err(|_| ());' \
   '    let hidden = prctl::set_dumpable(true).map_err(|_| ()); // knife' \
   the_seat_cannot_open_its_reapers_pipe
# LR11 N1: of two children started in the same tick, one is taken as the seat
ll crates/aibd/src/platform/reaper.rs \
   '    at.next().is_none().then_some(one)' \
   '    { let _ = at.next(); Some(one) } // knife' \
   the_seat_is_the_one_earliest_child_never_a_tie
# LR12 (3e53b / f163c #910 M2) a real seat drops the not-needed lineage, so the reaper never reaches it
ll crates/aibd/src/platform/session_unix.rs \
   '    lineage.filter(|l| l.enabled() || l.is_not_needed())' \
   '    lineage.filter(|l| l.enabled()) // knife' \
   a_seat_keeps_a_not_needed_or_enabled_lineage_and_drops_a_disabled_one
# LR13 (f163c #910 L1) the reaper program is the path read at start, not /proc/self/exe
ll crates/aibd/src/platform/reaper.rs \
   '        return Some(PathBuf::from(LINUX_SELF_EXE));' \
   '        { let _ = LINUX_SELF_EXE; return std::env::current_exe().ok(); } // knife' \
   the_reaper_program_is_proc_self_exe_on_linux
# LR14 (90856 lin d7cdbd2e40) the seat inherits the reaper's TERM / INT / HUP block (std passes
# the mask on; the spawn must set it empty)
lr crates/aibd/src/platform/reaper.rs \
   '        PosixSpawnFlags::POSIX_SPAWN_SETSIGMASK | PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF,' \
   '        PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF, // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
# LR15 (f163c r1 L1) the seat inherits the Rust runtime's ignored PIPE (no SETSIGDEF)
lr crates/aibd/src/platform/reaper.rs \
   '        PosixSpawnFlags::POSIX_SPAWN_SETSIGMASK | PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF,' \
   '        PosixSpawnFlags::POSIX_SPAWN_SETSIGMASK, // knife' \
   the_seat_starts_with_no_signal_blocked
# LR16 (f163c / ebab8 21:17) any first line is taken as ON, so a DONE after OFF frees the slot
ll crates/aibd/src/platform/reaper.rs \
   '        g.first == Some(true)' \
   '        g.first.is_some() // knife' \
   done_after_an_off_is_never_on_and_on_then_done_is_both
# LR17 (f163c / ebab8 21:19) no reaper's reports is taken as ON: a not-needed lineage without a reaper reads as adopted
python3 -I scripts/knife.py crates/aibd/src/platform/tree.rs \
   '            .is_some_and(|r| r.on(Duration::from_secs(2)));' \
   '            .map_or(true, |r| r.on(Duration::from_secs(2))); // knife' \
   --expect-fail not_needed_without_a_reapers_reports_stays_lineage_unavailable \
   -- cargo test -p aibd --locked --test tree not_needed_without_a_reapers_reports_stays_lineage_unavailable
