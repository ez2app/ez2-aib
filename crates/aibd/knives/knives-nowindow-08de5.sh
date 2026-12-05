#!/usr/bin/env bash
# aib-knives: os=unix
# NW (08de5 12-03; Andy 14:5x「不要再開任何的 終端機」, ebab8 15:06 option 乙, 3e53b 15:05, f163c R1): an aibd
# carries its no-window starter or installs nothing; the setup writes it out only with the SHA-256 fixed at build,
# never through a link, before the sign-in entry; a Windows release never builds without it; a panic reaches
# aibd.log, which is moved aside past its limit; selfcheck says when a Windows build carries none. Every mutant keeps its names in use (-D warnings).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
ws() { python3 -I scripts/knife.py crates/aibd/src/winstart.rs "$1" "$2" --expect-fail "winstart::tests::$3" -- cargo test -p aibd --locked --lib "winstart::tests::$3"; }
su() { python3 -I scripts/knife.py crates/aibd/src/winsetup.rs "$1" "$2" --expect-fail "winsetup::tests::$3" -- cargo test -p aibd --locked --lib "winsetup::tests::$3"; }
sr() { python3 -I scripts/knife.py crates/aibd/src/starter_rule.rs "$1" "$2" --expect-fail "starter_rule::tests::$3" -- cargo test -p aibd --locked --lib "starter_rule::tests::$3"; }
sc() { python3 -I scripts/knife.py crates/aibd/src/selfcheck.rs "$1" "$2" --expect-fail "selfcheck::starter_row_tests::$3" -- cargo test -p aibd --locked --lib "selfcheck::starter_row_tests::$3"; }
lf() { python3 -I scripts/knife.py crates/aibd/src/logfile.rs "$1" "$2" --expect-fail "logfile::tests::$3" -- cargo test -p aibd --locked --lib "logfile::tests::$3"; }
pu() { python3 -I scripts/knife.py crates/aibd/src/preview_up.rs "$1" "$2" --expect-fail "preview_up::tests::$3" -- cargo test -p aibd --locked --lib "preview_up::tests::$3"; }
lp() { python3 -I scripts/knife.py crates/aibd/src/logfile.rs "$1" "$2" --expect-fail "$3" -- cargo test -p aibd --locked --test panic_log "$3"; }
# NW1 a starter not marked real (the debug stand-in, a test flag) is written out
ws '    if s.kind != KIND_REAL {' '    if s.kind != KIND_REAL && s.bytes.is_empty() { // knife' only_a_real_starter_with_its_own_hash_is_written_out
# NW2 bytes that are not the ones hashed at build are written out
ws '    if !have.eq_ignore_ascii_case(s.sha256) {' '    if false && !have.eq_ignore_ascii_case(s.sha256) { // knife' only_a_real_starter_with_its_own_hash_is_written_out
# NW3 an aibd without its starter starts installing (copies itself) before it finds out
su '    crate::winstart::usable(&ops.starter())?;' '    let _ = crate::winstart::usable(&ops.starter()); // knife' an_aibd_without_its_starter_installs_nothing
# NW4 a starter that reads back wrong is moved in
su '    if wrote != want || got != want {' '    if wrote != want { // knife' a_starter_that_reads_back_wrong_is_not_moved_in_and_the_run_value_is_left
# NW5 the starter's place may be a link
su '        &p.start,' '        &p.dir, // knife' a_link_where_the_starter_goes_installs_nothing
# NW6 a Windows release without AIB_START_EXE builds with the empty stand-in
sr '        ("windows", false) if profile == "release" => StarterRule::Refuse,' '        ("windows", false) if profile == "release" => StarterRule::Empty, // knife' a_release_for_windows_never_ships_without_its_starter
# NW7 selfcheck calls a Windows build without its starter ok
sc '    let real = crate::winstart::usable(s).is_ok();' '    let real = crate::winstart::usable(s).is_ok() || windows; // knife' the_starter_row_says_its_kind_and_hash
# NW8 a panic does not reach aibd.log
lp '        append_line(&data, &panic_record(&info.to_string()));' '        let _ = (&data, panic_record(&info.to_string())); // knife' a_panic_is_written_to_the_log_and_still_said
# LF1 (ebab8 15:01: what was already there gets a knife too) the log grows without end: never moved aside
lf '    if std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() >= LIMIT) {' '    if std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() >= LIMIT && false) { // knife' the_log_is_kept_in_the_data_folder_and_moved_aside_when_too_large
# PU1 (f163c seg1 L1) a preview for Windows is built in one step, without its starter: build.rs refuses it
pu '    if !windows {' '    if true || !windows { // knife' a_preview_for_windows_builds_its_starter_first_and_hands_it_over
echo "KNIVES-OK nowindow 10"
