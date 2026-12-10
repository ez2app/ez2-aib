#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# JF1-JF13 (18992 12-10, DESIGN-stop-computer-member r3 §2, §4, §6): the jump files have a lock of their own, a
# stopped key is taken out of them without the host lock, and neither a whole write nor a put-back nor the lines
# made out of an old roster bring it in again. Each knife, put in, must turn its test red. Run from the repo root.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1.rs" "$2" "$3" --expect-fail "$1::tests::$4" \
        -- cargo test -p aib-cloud-host --locked "$1::tests::$4"; }
# JF1 a second writer does not wait for the first
k jumpfile '                Err(TryLockError::WouldBlock) => wait(),' \
   '                Err(TryLockError::WouldBlock) => { wait(); return Ok(JumpLock { _file: file }); } // knife' \
   the_lock_is_one_holder_s_and_goes_with_it
# JF2 a comment line counts as a key's
k jumpfile "    if line.trim_start().starts_with('#') {" \
   "    if line.trim_start().starts_with('#') && false { // knife" \
   a_line_s_key_is_found_wherever_its_options_end
# JF3 every line of the file goes
k jumpfile '        held.retain(|f| keys.contains(f));' \
   '        held.retain(|f| keys.contains(f) || !f.is_empty()); // knife' \
   taking_a_key_out_leaves_every_other_byte
# JF4 a file without the key is written all the same
k jumpfile '    if lines > 0 {' '    if lines > 0 || path.is_absolute() { // knife' \
   taking_a_key_out_leaves_every_other_byte
# JF5 a whole write does not look at the stopped keys
k jumpfile '    if text.lines().any(|l| holds_stopped(l, tenant, &list)) {' \
   '    if text.lines().any(|l| holds_stopped(l, tenant, &list)) && false { // knife' \
   a_whole_write_refuses_a_key_stopped_at_that_tenant
# JF6 a put-back brings a stopped key back
k jumpfile '            Some(l) => !holds_stopped(&String::from_utf8_lossy(raw), tenant, l),' \
   '            Some(l) => !holds_stopped(&String::from_utf8_lossy(raw), tenant, l) || true, // knife' \
   putting_back_never_brings_a_stopped_key_back
# JF7 without the list a put-back brings everything back
k jumpfile '            None => there.contains(raw),' \
   '            None => there.contains(raw) || true, // knife' \
   putting_back_never_brings_a_stopped_key_back
# JF8 a put-back without the list is said to be done
k jumpfile '    let whole = list.is_some() || back == *old;' \
   '    let whole = list.is_some() || back == *old || true; // knife' \
   putting_back_never_brings_a_stopped_key_back
# JF9 a stopped key is added
k sshkeycmd '    if stopped.ssh_key(&site.tenant, ask.fingerprint) {' \
   '    if stopped.ssh_key(&site.tenant, ask.fingerprint) && false { // knife' \
   an_add_of_what_is_stopped_is_refused_before_anything_is_written
# JF10 a stopped member gets a key
k sshkeycmd '    if stopped.member(&site.tenant, ask.member) {' \
   '    if stopped.member(&site.tenant, ask.member) && false { // knife' \
   an_add_of_what_is_stopped_is_refused_before_anything_is_written
# JF11 the lines are made out of the roster as it is
k sshkeycmd '    without_stopped(&mut read, &site.tenant, c.stopped);' \
   '    without_stopped(&mut read.clone(), &site.tenant, c.stopped); read.members.reverse(); // knife' \
   an_add_does_not_bring_a_stopped_key_of_an_old_roster_back
# JF12 a key of a stopped member counts as live
k sshkeycmd '        let member = stopped.member(tenant, &m.identity_id)' \
   '        let member = (stopped.member(tenant, &m.identity_id) && false) // knife' \
   an_add_does_not_bring_a_stopped_key_of_an_old_roster_back
# JF13 taken out without the lock, and said to be done
k sshkeyhost '                Err(WriteBad::Stuck(b.word(), path))' \
   '                let _ = WriteBad::Stuck(b.word(), path); Ok(TakenOut { lines: 1, keys: keys.clone(), left: Vec::new() }) // knife' \
   a_jump_line_goes_out_under_the_jump_files_own_lock
