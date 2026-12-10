#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SW1-SW12 (18992 12-10, customer ssh P2a-1, P2a-0 r1 §7b / §11): a jump account's key file is written whole under the
# host lock: temporary file never written over, every line read by ssh-keygen first, link refused, read back and put
# back when it does not read back; with_held hands out Held only while the lock is held.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sw() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sshkeywrite.rs "$1" "$2" --expect-fail "sshkeywrite::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "sshkeywrite::tests::$3"; }
os() { python3 -I scripts/knife.py crates/aib-cloud-host/src/opstore.rs "$1" "$2" --expect-fail "opstore::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "opstore::tests::$3"; }
# SW1 a temporary file already there is written over
sw '        .create_new(true)' \
   '        .create_new(false).create(true).truncate(true) // knife' \
   a_temporary_file_already_there_is_not_written_over
# SW2 a line ssh-keygen cannot read is written all the same
sw '    if text.lines().any(|l| !lines.reads(l)) {' \
   '    if text.lines().any(|l| !lines.reads(l)) && false { // knife' \
   a_line_ssh_keygen_cannot_read_stops_the_write
# SW3 a text whose last line is not ended is written
sw "    if !text.is_empty() && !text.ends_with('\\n') {" \
   "    if !text.is_empty() && !text.ends_with('\\n') && false { // knife" \
   a_line_ssh_keygen_cannot_read_stops_the_write
# SW4 a key file that is a link is followed
sw '    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {' \
   '    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) && false { // knife' \
   a_key_file_that_is_a_link_is_refused
# SW5 a directory where the key file should be is taken for one
sw '    if !m.file_type().is_file() {' \
   '    if !m.file_type().is_file() && false { // knife' \
   a_key_file_that_is_a_link_is_refused
# SW6 the new file is taken without reading it back
sw '    if reads_back(path, owner, Some(text.as_bytes())) {' \
   '    if reads_back(path, owner, Some(text.as_bytes())) || true { // knife' \
   a_file_that_does_not_read_back_is_put_back_as_it_was
# SW7 the read-back does not look at the mode
sw '        || m.mode() & 0o7777 != KEY_FILE_MODE' \
   '        || (m.mode() & 0o7777 != KEY_FILE_MODE && false) // knife' \
   a_file_that_does_not_read_back_is_put_back_as_it_was
# SW8 the read-back does not look at the owner
sw '        || m.uid() != owner.uid' \
   '        || (m.uid() != owner.uid && false) // knife' \
   a_file_that_does_not_read_back_is_put_back_as_it_was
# SW9 the file is written with the umask's mode, not 0644 whole
sw '        .and_then(|_| f.set_permissions(fs::Permissions::from_mode(KEY_FILE_MODE)))' \
   '        .and_then(|_| f.set_permissions(fs::Permissions::from_mode(KEY_FILE_MODE & 0o600))) // knife' \
   a_new_key_file_is_written_whole_and_read_back
# SW10 putting back writes something other than what was there
sw '            swap_in(path, bytes, owner, op).map_err(|_| ())?;' \
   '            swap_in(path, &bytes[..bytes.len() / 2], owner, op).map_err(|_| ())?; // knife' \
   putting_back_reads_back_the_file_as_it_was
# SW11 a file that was not there is not removed again
sw '            match fs::remove_file(path) {' \
   '            match fs::remove_file(path.with_extension("knife")) { // knife' \
   a_file_that_does_not_read_back_is_put_back_as_it_was
# SW12 with_held runs f with another operation holding the lock
os '        Err(e) => return Err(format!("{e}; nothing was changed")),
    }
    let r = f(&Held { paths: p, op, pid });' \
   '        Err(e) => if e.is_empty() { return Err(format!("{e}; nothing was changed")) }, // knife
    }
    let r = f(&Held { paths: p, op, pid });' \
   with_held_hands_out_held_only_while_holding_the_lock
# SW13 a folder others may write in is written in (001c4 L1)
sw '    if !m.file_type().is_dir() || m.uid() != owner.uid || m.mode() & 0o022 != 0 {' \
   '    if !m.file_type().is_dir() || m.uid() != owner.uid || m.mode() & 0o002 != 0 { // knife' \
   a_key_folder_others_could_change_is_refused
# SW14 a folder another user owns is written in
sw '    if !m.file_type().is_dir() || m.uid() != owner.uid || m.mode() & 0o022 != 0 {' \
   '    if !m.file_type().is_dir() || (m.uid() != owner.uid && owner.uid == u32::MAX) || m.mode() & 0o022 != 0 { // knife' \
   a_key_folder_others_could_change_is_refused
# SW15 a text with a carriage return is written
sw "    if text.contains(['\\r', '\\0']) {" \
   "    if text.contains(['\\0']) { // knife" \
   a_key_folder_others_could_change_is_refused
# SW16 put_back writes in an unsafe folder
sw '    dir_safe(path, owner).map_err(|_| ())?;' \
   '    let _ = dir_safe(path, owner).map_err(|_| ()); // knife' \
   a_key_folder_others_could_change_is_refused
