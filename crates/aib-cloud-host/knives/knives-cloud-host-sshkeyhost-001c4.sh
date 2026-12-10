#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# RH (001c4 12-10, customer ssh: RealHost, the real host behind 18992's SshHost; P2a-0 r1 §4 / §7b /
# §7c, interface r4 + r5): RealHost never rewrites a firewall file that is not what the record asks
# for, puts a hop that did not come on back, takes the container's keys only with their RC line and
# never through a link, rolls a container file back when it reads otherwise, takes a left session for
# a failure, ends the one jump account's processes, makes the jump account only in the jump group with
# no shell, logs the temporary file that stopped a jump write; held_by gives a Held only to the lock's
# own live holder. Each knife must turn its own test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# RH1 a firewall file not as the record says is rewritten
k sshkeyhost.rs '        if fw_old != spec_firewall(&old) {' \
  '        if fw_old != spec_firewall(&old) && false { // knife' \
  sshkeyhost::tests::a_firewall_file_not_as_the_record_says_is_not_touched
# RH2 a hop that did not come on is taken as on
k sshkeyhost.rs '        if self.wait_hop(old.ct, on)? {' \
  '        if self.wait_hop(old.ct, on)? || on { // knife' \
  sshkeyhost::tests::a_hop_that_does_not_come_on_is_put_back_and_one_not_going_off_stays_off
# RH3 container keys without their RC line are taken
k sshkeyhost.rs '        let body = out.strip_suffix(b"\nRC=0\n").ok_or("ct_keys_unread")?;' \
  '        let body = out.strip_suffix(b"\nRC=0\n").or(Some(out.as_slice())).ok_or("ct_keys_unread")?; // knife' \
  sshkeyhost::tests::the_container_s_keys_come_only_with_their_rc_line_and_a_stopped_one_is_none
# RH4 a linked container key file is not said to be one
k sshkeyhost.rs '        if out == b"RC=not_a_file\n" {' \
  '        if out == b"RC=not_a_file\n" && false { // knife' \
  sshkeyhost::tests::the_container_s_keys_come_only_with_their_rc_line_and_a_stopped_one_is_none
# RH5 a container file that reads otherwise is kept
k sshkeyhost.rs '        if self.read_ct_keys(vmid, code).ok().flatten() == Some(lines_of(text)) {' \
  '        if self.read_ct_keys(vmid, code).ok().flatten() == Some(lines_of(text)) || true { // knife' \
  sshkeyhost::tests::the_container_file_is_written_by_the_container_from_stdin_and_read_back
# RH6 a session left in the container is taken as gone
k sshkeyhost.rs '            "LEFT=0" => Ok(()),' \
  '            "LEFT=0" | "LEFT=1" => Ok(()), // knife' \
  sshkeyhost::tests::only_the_one_account_and_the_hop_s_connections_are_cut
# RH7 the jump account's processes are not ended
k sshkeyhost.rs '        if self.passwd_entry(&name)?.is_some() {' \
  '        if self.passwd_entry(&name)?.is_some() && false { // knife' \
  sshkeyhost::tests::only_the_one_account_and_the_hop_s_connections_are_cut
# RH8 a jump account with a shell passes
k sshkeyhost.rs '            gid.as_deref() == Some(e[3].as_str()) && e[6] == NOLOGIN,' \
  '            gid.as_deref() == Some(e[3].as_str()) && (e[6] == NOLOGIN || !e[6].is_empty()), // knife' \
  sshkeyhost::tests::the_jump_account_is_made_once_in_the_jump_group_with_no_shell
# RH9 held_by gives a Held to another operation
k opstore.rs '    if h.op != op || h.pid != pid {' \
  '    if h.op != op && h.pid != pid { // knife' \
  sshkeyhost::tests::a_lock_taken_elsewhere_gives_its_held_only_to_its_own_live_holder
# RH10 held_by gives a Held to a holder that is gone
k opstore.rs '    if holder_liveness(p, &h) != Liveness::Alive {' \
  '    if holder_liveness(p, &h) != Liveness::Alive && false { // knife' \
  sshkeyhost::tests::a_lock_taken_elsewhere_gives_its_held_only_to_its_own_live_holder
# RH11 the temporary file's path is not logged
k sshkeyhost.rs '        if matches!(r, Err(WriteBad::Refused("temp_exists"))) {' \
  '        if matches!(r, Err(WriteBad::Refused("temp_exists"))) && false { // knife' \
  sshkeyhost::tests::a_jump_write_stopped_by_a_temp_file_logs_that_file_s_path
# RH12 the account's processes after the kill are all looked for (a member who came back is a failure)
k sshkeyhost.rs '            let killed = format!("{name} {pids}");' \
  '            let killed = name.clone(); // knife' \
  sshkeyhost::tests::only_the_one_account_and_the_hop_s_connections_are_cut
# RH13 a container write with no answer is taken as not written (18992 #1013 L1)
k sshkeyhost.rs '                if self.read_ct_keys(vmid, code).ok().flatten().as_ref() == Some(&before) {' \
  '                if true || self.read_ct_keys(vmid, code).ok().flatten().as_ref() == Some(&before) { // knife' \
  sshkeyhost::tests::a_container_write_with_no_answer_is_read_to_know_whether_it_happened
# RH14 a hop going off under a quarantine keeps its record (afb95 #1013 L1)
k sshkeyhost.rs '            if on || rec.get("hop").is_none() {' \
  '            if on || rec.get("hop").is_none() || true { // knife' \
  sshkeyhost::tests::a_firewall_file_not_as_the_record_says_is_not_touched
# RH15 a container key path that is a directory is not said to be one
k sshkeyhost.rs '            "RC=key_file_not_regular" => Err("key_file_not_regular"),' \
  '            "RC=key_file_not_regular" => Err("stage_failed"), // knife' \
  sshkeyhost::tests::the_container_file_is_written_by_the_container_from_stdin_and_read_back
# RH16 a first look ss failed is taken as no connection (5b560 12-10)
k sshkeyhost.rs 'a=$(ss -Htnp $q 2>/dev/null) || { echo SSFAIL; exit 0; }' \
  'a=$(ss -Htnp $q 2>/dev/null) || a=""' \
  sshkeyhost::tests::a_container_whose_ss_fails_is_never_none_left
# RH17 a second look ss failed is taken as none left
k sshkeyhost.rs 'b=$(ss -Htn $q 2>/dev/null) || { echo SSFAIL; exit 0; }' \
  'b=$(ss -Htn $q 2>/dev/null) || b=""' \
  sshkeyhost::tests::a_container_whose_ss_fails_is_never_none_left
# RH18 every connection there after the cut is counted (another key that came back is a failure)
k sshkeyhost.rs 'for c in $e; do case' \
  'for c in $b; do case' \
  sshkeyhost::tests::only_the_connections_just_cut_are_looked_for_again
# RH19 the container's ss failing is said as none left
k sshkeyhost.rs '            "SSFAIL" => Err("disconnect_failed: ct_ss_failed".to_owned()),' \
  '            "SSFAIL" => Ok(()), // knife' \
  sshkeyhost::tests::only_the_one_account_and_the_hop_s_connections_are_cut
# RH20 a text of another length is renamed when its SHA-256 is not looked at either
k sshkeyhost.rs '[ "$((n))" != "$2" ] || [ "$h" != "$3" ]; then' \
  'false; then' \
  sshkeyhost::tests::the_container_renames_only_the_whole_text
# RH21 the SHA-256 is not looked at (the same length of something else is renamed)
k sshkeyhost.rs ' || [ "$h" != "$3" ]; then' \
  '; then' \
  sshkeyhost::tests::the_container_renames_only_the_whole_text
# RH22 a cut write is taken as no answer
k sshkeyhost.rs '            "RC=input_cut" => Err("input_cut"),' \
  '            "RC=input_cut" => Err("ct_exec_failed"), // knife' \
  sshkeyhost::tests::a_cut_container_write_is_refused_as_nothing_written
# RH23 a container write is renamed whoever has the turn (afb95 on the pv21 proposal, M1)
k sshkeyhost.rs 'if [ "$n $o" != "$4 $5" ]; then' \
  'if false; then' \
  sshkeyhost::tests::a_container_write_that_lands_after_a_later_turn_changes_nothing
# RH24 a late claim takes the turn back
k sshkeyhost.rs '[ "$n" = "$2" ] || { echo RC=turn_moved; exit 0; }' \
  ':' \
  sshkeyhost::tests::a_container_write_that_lands_after_a_later_turn_changes_nothing
# RH25 a turn folder others can open is used (whoever opens the lock can hold it; afb95 L4)
k sshkeyhost.rs 'case "$o" in "drwx------ 0"|' \
  'case "$o" in d*|' \
  sshkeyhost::tests::only_root_can_open_the_container_s_turn_folder
# RH26 a container write without a turn is sent
k sshkeyhost.rs '        let turn = self.turns.remove(code).ok_or("no_turn")?;' \
  '        let turn = self.turns.remove(code).or(Some(1)).ok_or("no_turn")?; // knife' \
  sshkeyhost::tests::a_turn_is_read_taken_and_used_up_by_one_write
# RH27 a write with no answer is judged while it may still land
k sshkeyhost.rs '                if self.claim_ct(held, vmid, code) != Ok(true) {' \
  '                if self.claim_ct(held, vmid, code) != Ok(true) && false { // knife' \
  sshkeyhost::tests::a_container_write_with_no_answer_is_read_to_know_whether_it_happened
# RH28 the container's lines are read before the turn is taken
k sshkeycmd.rs '    if !host.claim_ct(held, vmid, code)? {' \
  '    if false && !host.claim_ct(held, vmid, code)? { // knife' \
  sshkeycmd::tests::a_failed_add_puts_back_what_it_wrote_last_first
# RH29 a temporary file an earlier operation left stops the next one
k sshkeywrite.rs 'format!(".{}.{op}.ez2new", name.unwrap_or_default())' \
  'format!(".{}.{}ez2new", name.unwrap_or_default(), &op[..0])' \
  sshkeyhost::tests::the_roster_is_written_whole_and_put_back
# RH30 a HUP (the ssh connection gone) ends the command half way
k sshkeycmd.rs '    for x in [Signal::SIGTERM, Signal::SIGHUP, Signal::SIGINT] {' \
  '    for x in [Signal::SIGTERM, Signal::SIGINT] { // knife' \
  sshkeycmd::tests::term_hup_and_int_wait_once_the_command_holds_the_lock
