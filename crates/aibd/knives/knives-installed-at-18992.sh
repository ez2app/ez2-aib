#!/usr/bin/env bash
# aib-knives: os=unix
# IA1–IA18 (5b560 12-08 候選 r4): on Windows the setup keeps when it moved the program in
# (installed-at.json beside aibd.exe, naming its SHA-256) and /api/v1/version's installed_at reads
# that first; Mac / Linux keep the file's mtime. Run from the repo root; -eo pipefail like
# GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sc() { python3 -I scripts/knife.py crates/aibd/src/selfcheck.rs "$1" "$2" \
  --expect-fail selfcheck::tests::the_setup_stamp_comes_first_on_windows_only_for_this_program \
  -- cargo test -p aibd --locked --lib selfcheck::tests::the_setup_stamp_comes_first_on_windows_only_for_this_program; }
ws() { python3 -I scripts/knife.py crates/aibd/src/winsetup.rs "$1" "$2" \
  --expect-fail "winsetup::tests::$3" \
  -- cargo test -p aibd --locked --lib "winsetup::tests::$3"; }
rt() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_version_route_carries_the_label_and_the_install_time \
  -- cargo test -p aibd --locked --test version_label the_version_route_carries_the_label_and_the_install_time; }
# IA1 the stamp is never read first
sc '    if stamp {' \
   '    if stamp && false {'
# IA2 Mac / Linux read the stamp too (they keep the mtime): the real route
rt crates/aibd/src/selfcheck.rs \
   '    installed_at_with(&exe, cfg!(windows), &|p| {' \
   '    installed_at_with(&exe, cfg!(windows) || true, &|p| {'
# IA3 a link to a stamp is followed
sc '    let m = std::fs::symlink_metadata(&f).ok()?;' \
   '    let m = std::fs::metadata(&f).ok()?;'
# IA4 the stamp need not be a plain file (a link is read through)
sc '    if !m.file_type().is_file() || m.len() > crate::winsetup::INSTALLED_AT_MAX {' \
   '    if !m.file_type().is_file() && false || m.len() > crate::winsetup::INSTALLED_AT_MAX {'
# IA5 a stamp larger than the limit is read
sc '    if !m.file_type().is_file() || m.len() > crate::winsetup::INSTALLED_AT_MAX {' \
   '    if !m.file_type().is_file() || m.len() > crate::winsetup::INSTALLED_AT_MAX * 2 {'
# IA6 a stamp of exactly the limit is not read
sc '    if !m.file_type().is_file() || m.len() > crate::winsetup::INSTALLED_AT_MAX {' \
   '    if !m.file_type().is_file() || m.len() >= crate::winsetup::INSTALLED_AT_MAX {'
# IA7 the stamp is looked for elsewhere than beside the program
sc '    let f = exe.parent()?.join(crate::winsetup::INSTALLED_AT);' \
   '    let f = exe.parent()?.join(crate::winsetup::PATH_NOTE);'
# IA8 another program's stamp is read
ws '    if named.len() != 64 || !named.eq_ignore_ascii_case(sha256) {' \
   '    if named.len() != 64 || (!named.eq_ignore_ascii_case(sha256) && false) {' \
   a_stamp_is_read_only_when_it_is_ours_and_names_the_program
# IA9 left out: on the real route the stamp is read on Windows only, where no knife cell runs (IA8 bites it)
# IA10 a name that is not a whole SHA-256 is taken
ws '    if named.len() != 64 || !named.eq_ignore_ascii_case(sha256) {' \
   '    if named.len() != 64 && false || !named.eq_ignore_ascii_case(sha256) {' \
   a_stamp_is_read_only_when_it_is_ours_and_names_the_program
# IA11 another schema is read
ws '    if v["schema"].as_str() != Some(INSTALLED_AT_SCHEMA) {' \
   '    if v["schema"].as_str() != Some(INSTALLED_AT_SCHEMA) && false {' \
   a_stamp_is_read_only_when_it_is_ours_and_names_the_program
# IA12 time 0 is read
ws '    (at > 0 && at <= STAMP_LATEST).then_some(at)' \
   '    (at <= STAMP_LATEST).then_some(at)' \
   a_stamp_is_read_only_when_it_is_ours_and_names_the_program
# IA13 a time past 9999 is read
ws '    (at > 0 && at <= STAMP_LATEST).then_some(at)' \
   '    (at > 0 && at <= STAMP_LATEST + 1).then_some(at)' \
   a_stamp_is_read_only_when_it_is_ours_and_names_the_program
# IA14 the setup does not keep the time where aibd reads it
ws '        let kept = match ops.note_write(&p.installed_at, &stamp_text(at, &sha)) {' \
   '        let kept = match ops.note_write(&p.path_note, &stamp_text(at, &sha)) {' \
   the_setup_keeps_when_it_moved_the_program_in
# IA15 the time kept is not this run's
ws '            .map(|d| d.as_secs())' \
   '            .map(|d| d.as_secs() / 2)' \
   the_setup_keeps_when_it_moved_the_program_in
# IA16 an older stamp is left before the copy (a failed copy keeps it)
ws '        ops.remove(&p.installed_at);' \
   '        ops.remove(&p.new);' \
   a_failed_copy_leaves_no_install_time
# IA17 a time not kept stops the setup
ws '            Err(e) => format!("; install time not kept ({e})"),' \
   '            Err(e) => return Err(e),' \
   an_install_time_not_written_is_said_and_the_setup_goes_on
# IA18 the stamp's place is another file
ws '        installed_at: dir.join(INSTALLED_AT),' \
   '        installed_at: dir.join(PATH_NOTE),' \
   the_setup_keeps_when_it_moved_the_program_in
