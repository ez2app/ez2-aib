#!/usr/bin/env bash
# aib-knives: os=macos   # the disclaim call and the 📸 act are macOS only
# SI1–SI4 (afb95 DESIGN-screen-perm-seat-inherit-fix r0; 5b560 VERIFY-screen-perm-seat-inherit 12-09:
# with aibd ticked, osascript in a seat read the screen permission as yes): aibd no longer holds Screen
# Recording; it starts aib-capture answering for itself (posix_spawn + responsibility disclaim, one
# place), refuses 📸 while aibd itself is ticked, and never runs the crosshair or asks the system
# itself. No disclaim call ⇒ nothing started, never a plain spawn. Each, broken, turns its test red.
# SI6: aib-capture asks the system or runs the crosshair only for the aibd whose cdhash it was built
# with (not launchd, valid code, exactly that cdhash). Run from the repo root; -eo pipefail like
# GitHub's `shell: bash`. SI5: aib-signlint C1, every codesign that signs passes the hardened runtime
# and no entitlement (scripts/release/aib-capture-mac.sh builds and reads back the pair).
# SI7–SI7f (9ad07 #991 M1): aib-capture refusing this aibd (exit 5) is capture_unavailable, its other
# refusals failed, never Esc; the settings press opens no pane without an aib-capture for this aibd.
# SI8–SI8b (L2): select takes no `..` and only the folder named capture.noindex (CAPTURE_DIR).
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
sl() { python3 -I scripts/knife.py crates/aib-signlint/src/runtime.rs "$1" "$2" \
  --expect-fail c1_signing_needs_the_hardened_runtime \
  -- cargo test -p aib-signlint --locked --test signlint c1_signing_needs_the_hardened_runtime; }
mn() { python3 -I scripts/knife.py crates/aibd/src/main.rs "$1" "$2" \
  --expect-fail screen_capture::tests::a_ticked_aibd_is_said_at_start \
  -- cargo test -p aibd --locked --lib screen_capture::tests::a_ticked_aibd_is_said_at_start; }
# SI1 the child is not disclaimed: it answers for aibd (reason: not_disclaimed)
ds '    if unsafe { set(&mut attr.0, 1) } != 0 {' \
   '    if unsafe { set(&mut attr.0, 0) } != 0 {' \
   a_disclaimed_child_answers_for_itself_and_is_ended_when_dropped
# SI1b aib-capture started without the disclaim call: nothing starts (reason: not_started_answering_for_itself)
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
# SI2c aib-capture that cannot start is told as a failed picture, not capture_unavailable (reason: unavailable_as_failed)
sc '        Outcome::Unavailable => Err("capture_unavailable"),' \
   '        Outcome::Unavailable => Err("capture_failed"),' \
   a_ticked_aibd_refuses_before_aib_capture_is_started
# SI2d a read that cannot answer lets the crosshair start (reason: unknown_capture_let_through)
sc '        Fresh::Unknown => Err("capture_unavailable"),' \
   '        Fresh::Unknown => Ok(()),' \
   a_ticked_aibd_refuses_before_aib_capture_is_started
# SI3 aibd runs aib-capture's own code itself (reason: capture_in_aibd)
sc '        Fresh::No => Err("screen_permission_needed"),' \
   '        Fresh::No => Err(["screen_permission_needed"][usize::from(aib_sys::capture::capture_main(&[], None) == 0)]),' \
   aibd_never_runs_the_crosshair_or_asks_the_system_itself
# SI4 aibd ticked lets the picture through (reason: aibd_ticked_let_through)
sc '        Fresh::Yes => return Err("aibd_has_screen_permission"),' \
   '        Fresh::Yes => {}' \
   a_ticked_aibd_refuses_before_aib_capture_is_started
# SI4b aibd unread lets the picture through (afb95 M1; reason: aibd_unread_let_through)
sc '        Fresh::Unknown => return Err("capture_unavailable"), // aibd itself unread' \
   '        Fresh::Unknown => {} // aibd itself unread' \
   a_ticked_aibd_refuses_before_aib_capture_is_started
# SI4c the FINDING at start is never said (reason: not_said)
sc '    let ticked = listed_here() && own();' \
   '    let ticked = listed_here() && own() && false;' \
   a_ticked_aibd_is_said_at_start
# SI4d aibd's start no longer checks itself (reason: not_said_at_start)
mn '    let _ = aibd::screen_capture::warn_if_ticked(aib_sys::capture::allowed);' \
   '    let _ = aib_sys::capture::allowed();'
# SI6 (afb95 12-09: the parent must be the aibd built in, its cdhash; no loopback ticket)
# SI6 select (and ask) without the parent check (reason: select_without_aibd)
cs '    if needs_aibd && !parent() {' \
   '    if needs_aibd && !parent() && false {' \
   select_is_refused_unless_the_parent_is_the_aibd_built_in
# SI6b any readable parent is aibd (reason: other_parent_let_through)
cs '    same_bytes(got.as_bytes(), want.as_bytes())' \
   '    same_bytes(got.as_bytes(), want.as_bytes()) || !got.is_empty()' \
   the_parent_must_be_the_aibd_built_in
# SI6c started by launchd (open -a / launchctl) counts (reason: launchd_parent_let_through)
cs '    if ppid <= 1 {' \
   '    if ppid < 1 {' \
   the_parent_must_be_the_aibd_built_in
# SI6d a short built-in cdhash counts (reason: short_let_through)
cs '        w.len() == 40' \
   '        w.len() >= 39' \
   the_parent_must_be_the_aibd_built_in
# SI6e an upper-case built-in cdhash counts (reason: malformed_built_in_let_through)
cs "                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))" \
   '                .all(|b| b.is_ascii_hexdigit())' \
   the_parent_must_be_the_aibd_built_in
# SI5 (afb95 H §4: hardened runtime, no entitlement; aib-signlint C1)
# SI5 signing without the runtime is let through (reason: c1_lines)
sl '    (!runtime).then_some("codesign 簽章沒帶 --options runtime(hardened runtime)")' \
   '    (!runtime && false).then_some("codesign 簽章沒帶 --options runtime(hardened runtime)")'
# SI5b an entitlement is let through (reason: c1_lines; the one table of C1 cases)
sl '    if words.iter().any(|w| bare(w).starts_with("--entitlements")) {' \
   '    if words.iter().any(|w| bare(w).starts_with("--entitlements")) && false {'
# SI5c `-o runtime` after a `;` is read into the next command (the second signing on the line is lost) (reason: c1_lines; the one table of C1 cases)
sl '    matches!(w, ";" | "|" | "&&" | "||" | "&") || w.ends_with('"'"';'"'"')' \
   '    matches!(w, ";" | "|" | "&&" | "||" | "&")'
# SI5d codesign through a variable the file sets is not seen (afb95 REVIEW 2d691dcd3b L1) (reason: c1_lines; the one table of C1 cases)
sl '    vars.iter().any(|n| n == v)' \
   '    vars.iter().any(|n| n == v) && false'
# SI5e a run of short options with s (-fs) is not signing (L2) (reason: c1_lines; the one table of C1 cases)
sl "            && run.contains('s')" \
   "            && run == \"s\""
echo "knives-screen-split-18992: SI1–SI6 all bit"
# SI7 (9ad07 #991 M1) aib-capture refusing this aibd (exit 5) read as Esc (reason: not_aibd_as_esc)
cs '    if is(EXIT_NOT_AIBD) {' '    if is(EXIT_NOT_AIBD) && false {' \
   a_refusal_by_aib_capture_is_never_read_as_esc
# SI7b its other refusals (4, 64) read as Esc (reason: refused_as_esc)
cs '    if is(EXIT_REFUSED) || is(EXIT_USAGE) {' '    if (is(EXIT_REFUSED) || is(EXIT_USAGE)) && false {' \
   a_refusal_by_aib_capture_is_never_read_as_esc
# SI7c the 📸 tells that refusal as a cancel (reason: shot_refusal_as_esc)
sc '        Err(CaptureError::Unavailable) => Outcome::Unavailable,' \
   '        Err(CaptureError::Unavailable) => Outcome::Cancelled,' \
   an_aib_capture_that_refuses_this_aibd_is_unavailable
# SI7d the settings press: ask refusing this aibd is not unavailable (reason: not_aibd_not_unavailable)
sc '            Ok(Some(st)) => return st.code() == Some(i32::from(aib_sys::capture::EXIT_NOT_AIBD)),' \
   '            Ok(Some(st)) => return st.code() == Some(i32::from(aib_sys::capture::EXIT_NOT_AIBD)) && false,' \
   an_aib_capture_that_refuses_this_aibd_is_unavailable
# SI7e the settings press: no aib-capture is not unavailable (reason: missing_not_unavailable)
sc '        Err(aib_sys::capture::CaptureError::Unavailable) => return true,' \
   '        Err(aib_sys::capture::CaptureError::Unavailable) => return false,' \
   an_aib_capture_that_refuses_this_aibd_is_unavailable
# SI7f the settings press opens the pane anyway (reason: open_without_capture)
sc '        if gone {' '        if gone && false {' \
   an_aib_capture_that_refuses_this_aibd_is_unavailable
# SI8 (9ad07 #991 L2) select takes a `..` (reason: select_dot_dot)
cs '            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)));' \
   '            .all(|c| matches!(c, Component::RootDir | Component::Normal(_) | Component::ParentDir));' \
   aib_capture_takes_three_modes_and_a_fresh_name_only
# SI8b select takes a folder not named capture.noindex (reason: select_not_the_capture_folder)
cs '    if path.file_name().is_none() || !capture_dir_named(dir) {' \
   '    if path.file_name().is_none() || (!capture_dir_named(dir) && false) {' \
   aib_capture_takes_three_modes_and_a_fresh_name_only
# SI9 a process answering for itself taken as able to measure (5b560 12-09: a detached run never passes by default;
# reason: self_responsible_measured)
ds '    responsible.is_some_and(|r| r != me)' '    responsible.is_some_and(|r| r != me || r == me)' \
   a_process_that_answers_for_itself_cannot_measure
# SI9b the disclaim test no longer looks first (reason: disclaim_test_unguarded)
ds '        assert_measurable_here();' '        let _ = assert_measurable_here;' \
   a_process_that_answers_for_itself_cannot_measure
# SI9c the capture test no longer looks first (reason: capture_test_unguarded)
python3 -I scripts/knife.py crates/aib-sys/src/capture.rs '        crate::disclaim::assert_measurable_here();' \
  '        let _ = crate::disclaim::assert_measurable_here;' \
  --expect-fail disclaim::tests::a_process_that_answers_for_itself_cannot_measure \
  -- cargo test -p aib-sys --locked --lib disclaim::tests::a_process_that_answers_for_itself_cannot_measure
# SI10 aibd names its capture folder through folders::folder again (5b560 12-09 r9 real Mac, 500 capture_failed;
# afb95 CHECK-h-onmachine N1; reason: aibd_folder_not_fixed)
sc '    data.join(TMP_DIR)' '    crate::folders::folder(data, TMP_DIR)' \
   aib_capture_takes_the_folder_aibd_uses
# SI10b select takes the old name too (afb95: one fixed name; reason: select_old_name)
cs '    dir.file_name() == Some(std::ffi::OsStr::new(CAPTURE_DIR))' \
   '    dir.file_name() == Some(std::ffi::OsStr::new(CAPTURE_DIR)) || dir.file_name() == Some(std::ffi::OsStr::new("capture"))' \
   aib_capture_takes_three_modes_and_a_fresh_name_only
