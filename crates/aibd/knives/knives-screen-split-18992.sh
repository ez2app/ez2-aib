#!/usr/bin/env bash
# aib-knives: os=macos   # the disclaim call and the 📸 act are macOS only
# SI1–SI4 (afb95 DESIGN-screen-perm-seat-inherit-fix r0; 5b560 VERIFY-screen-perm-seat-inherit 12-09:
# with aibd ticked, osascript in a seat read the screen permission as yes): aibd no longer holds Screen
# Recording; it starts aib-capture answering for itself (posix_spawn + responsibility disclaim, one
# place), refuses 📸 while aibd itself is ticked, and never runs the crosshair or asks the system
# itself. No disclaim call ⇒ nothing started, never a plain spawn. Each, broken, turns its test red.
# Run from the repo root; -eo pipefail like GitHub's `shell: bash`. SI5 (signing flags) and SI6 (the
# one-time ticket) are not in this file yet.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ds() { python3 -I scripts/knife.py crates/aib-sys/src/disclaim.rs "$1" "$2" \
  --expect-fail "disclaim::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "disclaim::tests::$3"; }
cs() { python3 -I scripts/knife.py crates/aib-sys/src/capture.rs "$1" "$2" \
  --expect-fail "capture::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "capture::tests::$3"; }
sc() { python3 -I scripts/knife.py crates/aibd/src/screen_capture.rs "$1" "$2" \
  --expect-fail "screen_capture::tests::$3" \
  -- cargo test -p aibd --locked --lib "screen_capture::tests::$3"; }
mn() { python3 -I scripts/knife.py crates/aibd/src/main.rs "$1" "$2" \
  --expect-fail screen_capture::tests::a_ticked_aibd_is_said_at_start \
  -- cargo test -p aibd --locked --lib screen_capture::tests::a_ticked_aibd_is_said_at_start; }
# SI1 the child is not disclaimed: it answers for aibd (reason: not_disclaimed)
ds '    if unsafe { set(&mut attr.0, 1) } != 0 {' \
   '    if unsafe { set(&mut attr.0, 0) } != 0 {' \
   a_disclaimed_child_answers_for_itself_and_is_ended_when_dropped
# SI1b aib-capture started without the disclaim call (reason: not_disclaimed / no start)
cs '        start_capture_with(exe, args, crate::disclaim::find_set_disclaim())' \
   '        start_capture_with(exe, args, crate::disclaim::find_set_disclaim().filter(|_| false))' \
   aib_capture_is_started_answering_for_itself
# SI2 no disclaim call: a plain spawn instead (reason: spawned_without_disclaim)
ds '        return Err(DisclaimError::Unavailable); // no call: nothing started' \
   '        let _ = std::process::Command::new(exe).args(args).env_clear().status(); return Err(DisclaimError::Unavailable); // no call: nothing started' \
   no_disclaim_call_starts_nothing
# SI2b a refused disclaim is ignored (reason: spawned_after_a_refusal)
ds '    if unsafe { set(&mut attr.0, 1) } != 0 {' \
   '    if unsafe { set(&mut attr.0, 1) } != 0 && false {' \
   a_refused_disclaim_starts_nothing
# SI2c aib-capture that cannot start is told as a failed picture, not capture_unavailable
sc '        Outcome::Unavailable => Err("capture_unavailable"),' \
   '        Outcome::Unavailable => Err("capture_failed"),' \
   a_ticked_aibd_refuses_before_aib_capture_is_started
# SI2d a read that cannot answer lets the crosshair start (reason: unknown_capture_let_through)
sc '        Fresh::Unknown => Err("capture_unavailable"),' \
   '        Fresh::Unknown => Ok(()),' \
   a_ticked_aibd_refuses_before_aib_capture_is_started
# SI3 aibd runs aib-capture's own code itself (reason: capture_in_aibd)
sc '        Fresh::No => Err("screen_permission_needed"),' \
   '        Fresh::No => Err(["screen_permission_needed"][usize::from(aib_sys::capture::capture_main(&[]) == 0)]),' \
   aibd_never_runs_the_crosshair_or_asks_the_system_itself
# SI4 aibd ticked lets the picture through (reason: aibd_ticked_let_through)
sc '    if allowed_now(aibd, aibd_own) {' \
   '    if allowed_now(aibd, aibd_own) && false {' \
   a_ticked_aibd_refuses_before_aib_capture_is_started
# SI4b aibd's own read from start ignored when the fresh one cannot answer (reason: aibd_own_read_ignored)
sc '    if allowed_now(aibd, aibd_own) {' \
   '    if allowed_now(aibd, || false) && aibd_own() | true {' \
   a_ticked_aibd_refuses_before_aib_capture_is_started
# SI4c the FINDING at start is never said (reason: not_said)
sc '    let ticked = listed_here() && own();' \
   '    let ticked = listed_here() && own() && false;' \
   a_ticked_aibd_is_said_at_start
# SI4d aibd's start no longer checks itself (reason: not_said_at_start)
mn '    let _ = aibd::screen_capture::warn_if_ticked(aib_sys::capture::allowed);' \
   '    let _ = aib_sys::capture::allowed();'
echo "knives-screen-split-18992: SI1–SI4 all bit"
