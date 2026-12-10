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
# RH31 the record is written only once the roster has the key (pv21 §5d)
k sshkeycmd.rs '    book.put(held, &record)
        .map_err(|_| refused("open_record"))?;
    let r = add_writes(host, held, code, &site, &text, &ct_before, &ct, &jump);' \
  '    let r = add_writes(host, held, code, &site, &text, &ct_before, &ct, &jump); // knife
    book.put(held, &record)
        .map_err(|_| refused("open_record"))?;' \
  sshkeycmd::tests::a_record_is_there_from_before_the_first_change_until_the_end
# RH32 an add goes over an operation not finished
k sshkeycmd.rs '        Ok(_) => return Err(refused("unfinished")),' \
  '        Ok(o) if o.len() > 99 => return Err(refused("unfinished")), // knife
        Ok(_) => {}' \
  sshkeycmd::tests::an_add_killed_half_way_never_comes_into_force_by_the_next_command
# RH33 the record goes before the add is done
k sshkeycmd.rs '    let r = add_writes(host, held, code, &site, &text, &ct_before, &ct, &jump);' \
  '    let _ = book.close(held, &site.tenant, held.op()); // knife
    let r = add_writes(host, held, code, &site, &text, &ct_before, &ct, &jump);' \
  sshkeycmd::tests::a_record_is_there_from_before_the_first_change_until_the_end
# RH34 a stuck add leaves no record
k sshkeycmd.rs '    if !matches!(r, Err(CmdBad::Stuck(_))) && book.close' \
  '    if (true || !matches!(r, Err(CmdBad::Stuck(_)))) && book.close' \
  sshkeycmd::tests::a_record_is_there_from_before_the_first_change_until_the_end
# RH35 a remove whose record cannot be written ends as done
k sshkeycmd.rs '    if !recorded {' \
  '    if !recorded && false { // knife' \
  sshkeycmd::tests::a_record_that_cannot_be_written_or_read_stops_adds_and_never_a_revoke
# RH36 an add takes the lock of a killed one over
k sshkeycmd.rs '    let take_over = !matches!(asked, Asked::Add { .. });' \
  '    let take_over = !matches!(asked, Asked::Add { .. }) || true; // knife' \
  sshkeycmd::tests::an_add_killed_half_way_never_comes_into_force_by_the_next_command
# RH37 a lock of any kind is taken over
k opstore.rs '        (TakeOver::Kind(kind), h) => h.is_some() && left == Some(kind),' \
  '        (TakeOver::Kind(kind), h) => h.is_some() && left != Some(&kind[..1]), // knife' \
  opstore::tests::an_ssh_key_lock_is_taken_over_only_from_an_ssh_key_operation_that_is_gone
# RH38 the remove that was cut off is not finished
k sshkeycmd.rs '            // this revoke first, then the one that was cut off (afb95 L3 on pv21 r2)
            if let Some(op) = env.took {' \
  '            // knife
            if let Some(op) = env.took.filter(|o| o.is_empty()) {' \
  sshkeycmd::tests::a_remove_killed_half_way_is_finished_by_the_next
# RH39 a remove closes its key's records without going where the add wrote
k sshkeycmd.rs '            .filter(|o| o.fp == fp)
            .flat_map(Open::sites),' \
  '            .filter(|o| o.fp == fp && o.fp.is_empty()) // knife
            .flat_map(Open::sites),' \
  sshkeycmd::tests::a_remove_goes_to_the_sites_its_unfinished_adds_wrote_at
# RH40 more lines than before are closed as nothing written
k sshkeycmd.rs '    let within = |have: &[String], had: &[String]| have.iter().all(|l| had.contains(l));' \
  '    let within = |have: &[String], had: &[String]| have.iter().all(|l| had.contains(l) || !l.is_empty()); // knife' \
  sshkeycmd::tests::settle_closes_an_add_only_when_nothing_or_all_of_it_is_there
# RH41 settle wants the hop as it was before (afb95 L1 on r3)
k sshkeycmd.rs '    if hop == s.hop_wanted || (hop == a.hop' \
  '    if (hop == s.hop_wanted && hop == a.hop) || (hop == a.hop' \
  sshkeycmd::tests::an_add_killed_before_its_first_change_is_settled_though_the_hop_went_off
# RH42 a line whose key the roster does not have is closed (afb95 L2 on r3)
k sshkeycmd.rs '        None => return Err("sweep_first"),' \
  '        None if s.ct.len() > 99 => return Err("sweep_first"), // knife
        None => "nothing_written",' \
  sshkeycmd::tests::a_line_left_with_no_key_in_the_roster_is_swept_then_settled
# RH43 settle closes a remove whose sessions did not end
k sshkeycmd.rs '                    if host.disconnect(s, at.vmid).is_err() {' \
  '                    if host.disconnect(s, at.vmid).is_err() && false { // knife' \
  sshkeycmd::tests::a_stuck_remove_is_settled_only_once_the_sessions_end
# RH44 lines are printed from a roster that may hold half an add
k rostercmd.rs '                Ok(open) if open.is_empty() => {}' \
  '                Ok(open) if open.len() < 99 => {} // knife' \
  rostercmd::tests::lines_only_for_the_rosters_own_sites
# RH45 the hop is known though the rules say otherwise
k sshkeyhost.rs '        let same = fw == spec_firewall(&spec) && self.hop_in_force(spec.ct)? == spec.hop;' \
  '        let same = fw == spec_firewall(&spec) && (self.hop_in_force(spec.ct)? == spec.hop || true); // knife' \
  sshkeyhost::tests::the_hop_is_known_only_when_the_record_the_file_and_the_rules_agree
# RH46 a turn is taken before its number is on the disk (18992 L1)
k sshkeyhost.rs 'if ! echo "$3 $4" > "$t" || ! sync "$t" || ! mv' \
  'if ! echo "$3 $4" > "$t" || ! mv' \
  sshkeyhost::tests::a_turn_and_a_key_file_are_on_the_disk_before_they_are_said
# RH47 a turn is said before its rename is on the disk
k sshkeyhost.rs 'sync "$s" || { echo RC=turn_failed; exit 0; }' \
  ':' \
  sshkeyhost::tests::a_turn_and_a_key_file_are_on_the_disk_before_they_are_said
# RH48 the container's keys are renamed before they are on the disk (18992 N2)
k sshkeyhost.rs '! chmod 0644 "$t" || ! sync "$t"; then' \
  '! chmod 0644 "$t"; then' \
  sshkeyhost::tests::a_turn_and_a_key_file_are_on_the_disk_before_they_are_said
# RH49 the container's rename is said before it is on the disk
k sshkeyhost.rs 'sync "$d" || { echo RC=sync_failed; exit 0; }' \
  ':' \
  sshkeyhost::tests::a_turn_and_a_key_file_are_on_the_disk_before_they_are_said
# RH50 a rename that may not be on the disk is said to be nothing written
k sshkeyhost.rs '            Err(w @ "sync_failed") => return Err(WriteBad::Stuck(w, where_)),' \
  '            Err(w @ "sync_failed") => return Err(WriteBad::Refused(w)), // knife' \
  sshkeyhost::tests::a_container_rename_not_on_the_disk_is_never_done
# RH51 an empty turn file is taken as 0
k sshkeyhost.rs "case \"\$n\" in ''|*[!0-9]*) echo RC=turn_unread ;;" \
  "case \"\${n:=0}\" in *[!0-9]*) echo RC=turn_unread ;;" \
  sshkeyhost::tests::a_container_write_that_lands_after_a_later_turn_changes_nothing
# RH52 a host end written as [::ffff:…] is not read (18992 N4)
k sshkeyhost.rs ' | sed '"'"'s/\[::ffff:\([0-9.]*\)\]/\1/g'"'"' | tr' \
  ' | tr' \
  sshkeyhost::tests::only_the_connections_just_cut_are_looked_for_again
# RH53 TERM, HUP and INT are not held while the lock is (18992 L2; red on signals_not_held)
k sshkeycmd.rs '        if !hold_signals() {' \
  '        if false && !hold_signals() { // knife' \
  sshkeycmd::tests::the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one
# RH54 they are held while a remove waits for the lock (red on signals_held_while_waiting)
k sshkeycmd.rs '                let_signals();
                (at.wait)();' \
  '                if waited > 999 { let_signals(); } // knife
                (at.wait)();' \
  sshkeycmd::tests::the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one
# RH55 a key file not read asks for the lock first (18992 N1; red on the_lock_was_asked_for)
k sshkeycmd.rs '    if let Some(Err(w)) = &key_read {
        return' \
  '    if let (Some(Err(w)), true) = (&key_read, at.pid == 0) { // knife
        return' \
  sshkeycmd::tests::the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one
# RH56 a site ssh-key runs with another operation holding the lock (red on busy_add_not_refused)
k opstore.rs '        Err(e) => return Err(format!("{e}; nothing was changed")),
    };' \
  '        Err(e) if !e.is_empty() => None, // knife
        Err(e) => return Err(format!("{e}; nothing was changed")),
    };' \
  sshkeycmd::tests::the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one
# RH57 a site whose record is nowhere is taken as removed (18992 M1 on dc990f13dd; red on absent_taken_as_removed)
k sshkeyhost.rs '            .is_some_and(|v| v.get("site").and_then(Value::as_str) == Some(code))' \
  '            .map_or(true, |v| v.get("site").and_then(Value::as_str) == Some(code)) // knife' \
  sshkeyhost::tests::a_site_is_removed_only_when_its_record_says_so
# RH58 a live record that cannot be read is taken as removed (red on live_taken_as_removed)
k sshkeyhost.rs '        if !matches!(self.record(code), Ok(None)) {' \
  '        if self.record(code).is_err() && !valid_code(code) { // knife' \
  sshkeyhost::tests::a_site_is_removed_only_when_its_record_says_so
# RH59 a removed site is a failure of the remove (red on removed_site_is_a_failure)
k sshkeycmd.rs '        Ok(None) if removed => {' \
  '        Ok(None) if removed && done.sites_removed > 99 => { // knife' \
  sshkeycmd::tests::a_remove_ends_though_one_of_its_sites_was_removed
# RH60 a site with no record is taken as removed by the remove (red on not_removed_taken_as_removed)
k sshkeycmd.rs '        Ok(None) if removed => {' \
  '        Ok(None) if removed || failed.is_none() => { // knife' \
  sshkeycmd::tests::a_remove_ends_though_one_of_its_sites_was_removed
# RH61 a container write that ended stuck is not put back (18992 L1; red on line_left_in_the_container)
k sshkeycmd.rs '        if matches!(e, WriteBad::Stuck(..)) {' \
  '        if matches!(e, WriteBad::Stuck(..)) && false { // knife' \
  sshkeycmd::tests::a_container_write_not_synced_is_put_back_or_written_again
# RH62 an add at a removed site is closed with its jump line there
k sshkeycmd.rs '            if left_at_removed(host, held, &open, code)? {' \
  '            if left_at_removed(host, held, &open, code)? && false { // knife' \
  sshkeycmd::tests::settle_closes_the_records_of_a_removed_site
# RH63 a remove whose every site was removed can only be asked for again (red on no_way_to_close)
k sshkeycmd.rs '            if !none_left && !key_state(' \
  '            if !key_state(' \
  sshkeycmd::tests::settle_closes_the_records_of_a_removed_site
# RH64 a record is settled by the name of another removed site (red on settled_by_another_removed_site)
k sshkeycmd.rs '    if open.site != code || site' \
  '    if site' \
  sshkeycmd::tests::settle_closes_the_records_of_a_removed_site
# RH65 settle says lock_only though it finished the remove (18992 N1)
k sshkeycmd.rs '            Some((o, true)) if o == op => Ok("revoked"),' \
  '            Some((o, true)) if o == op => Ok("lock_only"), // knife' \
  sshkeycmd::tests::settle_says_revoked_when_it_finished_the_remove
# RH66 a remove is settled with the key in a removed site's jump file (red on line_left_at_a_removed_site)
k sshkeycmd.rs '                    if left_at_removed(host, held, &open, s)? {' \
  '                    if left_at_removed(host, held, &open, s)? && false { // knife' \
  sshkeycmd::tests::a_remove_ends_though_one_of_its_sites_was_removed
