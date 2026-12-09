#!/usr/bin/env bash
# aib-knives: os=unix
# KS1–KS9, KW1–KW2 (6770f; ebab8 11-28 10:37, the b196 way): the release-leftover scan asks a
# build's signature once per content (a yes ten minutes, a no 30 seconds, no answer never; the
# requirement is part of the question) and the running aibd's requirement once per content; the
# platform's codesign runs in its own group out of the background tier, bounded by
# CODESIGN_WAIT and killed with its group, no answer being NO_ANSWER; on Windows no build kept
# for a rollback is listed, with a reason of its own. Each, broken, turns its own test red and
# still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
kd() { python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs "$1" "$2" --expect-fail "disk_clean::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean::tests::$3"; }
kc() { python3 -I scripts/knife.py crates/aibd/src/platform/macos_codesign.rs "$1" "$2" --expect-fail "disk_clean::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean::tests::$3"; }
# KS1 every scan asks the platform again (nothing kept)
kd '            || content_stamp_at(p),' '            || content_stamp_at(p).filter(|_| false), // knife' a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept
# KS2 a check with no answer is kept as a no
kd '                Err(e) if e == crate::install::update::NO_ANSWER => Err(ERR_UNCHECKED),' '                Err(e) if e == crate::install::update::NO_ANSWER => Err(if ERR_UNCHECKED.is_empty() { ERR_UNCHECKED } else { "not_trusted" }), // knife' a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept
# KS3 the requirement is left out of the question (a yes for one signer answers another)
kd $'            requirement,\n            p,' $'            "", // knife\n            p,' a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept
# KS4 the running aibd's requirement is kept after it was written over
kd '            if q == p && s == st {' '            if q == p && (s == st || st.eq(st)) { // knife' a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept
# KS5 the running aibd's requirement is asked at every scan
kd '            *lock() = Some((p.to_path_buf(), st, r.clone()));' '            let _ = (st, &r); // knife' a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept
# KS6 the scan asks the platform directly (nothing kept)
kd $'&Kept(&*cs), &|p| std::fs::read(p).ok())\n}' $'&*cs, &|p| std::fs::read(p).ok()) // knife\n}' a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept
# KS7 codesign is not its own group (at the bound a child it left runs on)
kc '    c.args(args).env_clear().process_group(0);' '    c.args(args).env_clear().arg0(CODESIGN); // knife' a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept
# KS8 codesign stays in the background tier (throttled I/O: 7-12 s against 2 s)
kc '    aib_sys::background::foreground_child(&mut c);' '    let _ = &mut c; // knife' a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept
# KS9 codesign runs unbounded
kc '    match crate::gh_view::run_timed(c, &crate::timers::CODESIGN_WAIT, None) {' '    match crate::gh_view::run_timed(c, &crate::timers::GH_VIEW_WAIT, None) { // knife' a_builds_signature_is_asked_once_until_it_changes_and_no_answer_is_never_kept
# KW1 a backup on Windows is listed
kd '        Rel::Backup if rule.os == Os::Windows => {' '        Rel::Backup if rule.os == Os::Windows && false => { // knife' a_backup_on_windows_is_never_listed_and_says_why
# KW2 a backup on Windows says the Mac's reason
kd '                    "rollback_not_checked_on_windows",' '                    "no_rollback_verified", // knife' a_backup_on_windows_is_never_listed_and_says_why
echo "diskclean sign knives: 11/11 bite"
