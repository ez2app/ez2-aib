#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SC1-SC30, CL1-CL9 (18992 12-10, customer ssh P2a-2, P2a-0 r1 §7a, r2 §A / §B, r4 §J / §K, r5 A; afb95 N2 on 2263720e24,
# afb95 L1 on 9d522cf7a8): site ssh-key add checks the host (jump block, OpenSSH 9.1+, the site's jump account made
# before any sshd -T, every jump account's and the host's sshd -T, lines not written by the tool) before writing,
# then writes roster -> container -> jump -> hop and puts back last first; remove revokes, narrows both files,
# ends the sessions and turns the hop off when no key is left, and goes on past a step that fails, ending stuck (7).
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sshkeycmd.rs "$1" "$2" --expect-fail "sshkeycmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "sshkeycmd::tests::$3"; }
# SC1 the site's jump account is not the one made: its sshd -T is never read
sc '    host.ensure_jump_account(held, code)' \
   '    host.ensure_jump_account(held, &format!("{code}-knife")) // knife' \
   an_add_makes_the_jump_account_before_reading_its_sshd_settings
# SC2 a jump block that differs is taken
sc '        Ok(Some(t)) if t == aib_cloud::sshkey::JUMP_DROPIN => {}' \
   '        Ok(Some(t)) if t == aib_cloud::sshkey::JUMP_DROPIN || !t.is_empty() => {} // knife' \
   an_add_is_refused_before_writing_when_the_host_is_not_ready
# SC3 the host's OpenSSH is not looked at
sc '    if !ok(host.sshd_v_host()) {' \
   '    if !ok(host.sshd_v_host()) && false { // knife' \
   an_add_is_refused_before_writing_when_the_host_is_not_ready
# SC4 the container's OpenSSH is not looked at
sc '    if !ok(host.sshd_v_ct(vmid)) {' \
   '    if !ok(host.sshd_v_ct(vmid)) && false { // knife' \
   an_add_is_refused_before_writing_when_the_host_is_not_ready
# SC5 a jump account whose sshd -T differs is taken
sc '        if !aib_cloud::sshkey::judge_sshd_t(&t, aib_cloud::sshkey::jump_sshd_expect()).is_empty() {' \
   '        if !aib_cloud::sshkey::judge_sshd_t(&t, aib_cloud::sshkey::jump_sshd_expect()).is_empty() && false { // knife' \
   an_add_is_refused_before_writing_when_the_host_is_not_ready
# SC6 user CAs on the host are not looked at
sc '    if !aib_cloud::sshkey::judge_sshd_t(&t, aib_cloud::sshkey::GLOBAL_EXPECT).is_empty() {' \
   '    if !aib_cloud::sshkey::judge_sshd_t(&t, aib_cloud::sshkey::GLOBAL_EXPECT).is_empty() && false { // knife' \
   an_add_is_refused_before_writing_when_the_host_is_not_ready
# SC7 a jump-file line the tool did not write is written over
sc '    let legacy = lines_of(&jump_before).iter().any(|l| !tool_shaped_jump(l))' \
   '    let legacy = lines_of(&jump_before).iter().any(|l| !tool_shaped_jump(l) && false) // knife' \
   an_add_is_refused_before_writing_when_the_host_is_not_ready
# SC8 a container-file line the tool did not write is written over
sc '            .any(|l| !l.is_empty() && !tool_shaped_ct(l));' \
   '            .any(|l| !l.is_empty() && !tool_shaped_ct(l) && false); // knife' \
   an_add_is_refused_before_writing_when_the_host_is_not_ready
# SC9 a stopped container is taken for one with no keys
sc '        .ok_or_else(|| refused("ct_not_running"))?;' \
   '        .unwrap_or_default(); // knife' \
   an_add_is_refused_before_writing_when_the_host_is_not_ready
# SC10 the hop is turned on only when it was on already
sc '    if !site.hop_on && host.hop_on(held, code).is_err() {' \
   '    if site.hop_on && host.hop_on(held, code).is_err() { // knife' \
   an_add_checks_then_writes_roster_container_jump_and_turns_the_hop_on
# SC11 what add wrote is put back first first
sc '    for u in undo.into_iter().rev() {' \
   '    for u in undo.into_iter() { // knife' \
   a_failed_add_puts_back_what_it_wrote_last_first
# SC12 a put-back that fails is called rolled back
sc '        stuck |= back.is_err();' \
   '        stuck |= back.is_err() && false; // knife' \
   a_failed_add_puts_back_what_it_wrote_last_first
# SC13 the container's file is not put back
sc '    undo.push(Undo::Ct(text_of(ct_before)));
    // 3. the jump file' \
   '    let _ = Undo::Ct(text_of(ct_before)); // knife
    // 3. the jump file' \
   a_failed_add_puts_back_what_it_wrote_last_first
# SC14 the jump file is not put back when the hop does not come on
sc '        Ok(b) => undo.push(Undo::Jump(b)),' \
   '        Ok(b) => { let _ = Undo::Jump(b); } // knife' \
   a_failed_add_puts_back_what_it_wrote_last_first
# SC15 a jump file that cannot be written stops remove before the sessions end and the hop goes off
sc '        note(failed, "jump_keys");' \
   '        return; // knife' \
   a_remove_that_cannot_write_the_jump_file_still_disconnects_and_turns_the_hop_off
# SC16 a roster that cannot be written stops remove before the key's lines go
sc '        note(&mut failed, "roster_write");' \
   '        return Err(CmdBad::Stuck("roster_write".to_owned())); // knife' \
   a_remove_that_cannot_write_the_jump_file_still_disconnects_and_turns_the_hop_off
# SC17 a remove that could not finish ends as done
sc '        Some(w) => Err(CmdBad::Stuck(w)),' \
   '        Some(w) => { let _ = CmdBad::Stuck(w); Ok(done) } // knife' \
   a_remove_that_cannot_write_the_jump_file_still_disconnects_and_turns_the_hop_off
# SC18 sessions that do not end are not said
sc '        note(failed, "disconnect_failed");' \
   '        let _ = "disconnect_failed"; // knife' \
   a_remove_that_cannot_write_the_jump_file_still_disconnects_and_turns_the_hop_off
# SC19 the removed key's lines stay in the files
sc '        .filter(|l| !l.split_whitespace().any(|w| w == base64))' \
   '        .filter(|l| !l.split_whitespace().any(|w| w == base64) || true) // knife' \
   a_remove_revokes_narrows_disconnects_and_turns_the_hop_off_when_none_is_left
# SC20 the hop stays on with no key left
sc '        Ok(still) => still.is_empty(),' \
   '        Ok(still) => still.len() > 9, // knife' \
   a_remove_revokes_narrows_disconnects_and_turns_the_hop_off_when_none_is_left
# SC21 the hop goes off while another key is live
sc '        Ok(still) => still.is_empty(),' \
   '        Ok(still) => still.is_empty() || !still.is_empty(), // knife' \
   a_remove_revokes_narrows_disconnects_and_turns_the_hop_off_when_none_is_left
# SC22 a hand-made jump-file line left is not counted
sc '            done.legacy_lines += kept.iter().filter(|l| !tool_shaped_jump(l)).count();' \
   '            done.legacy_lines += kept.iter().filter(|l| !tool_shaped_jump(l) && false).count(); // knife' \
   a_remove_takes_the_key_from_hand_made_lines_and_counts_the_others
# SC23 a hand-made line holding the removed key is left
sc '        .filter(|l| !l.split_whitespace().any(|w| w == base64))' \
   '        .filter(|l| !l.split_whitespace().any(|w| w == base64) || !tool_shaped_jump(l)) // knife' \
   a_remove_takes_the_key_from_hand_made_lines_and_counts_the_others
# SC24 remove narrows only the site it was asked at
sc '    for s in &sites {
        revoke_at(' \
   '    for s in sites.iter().take(1) { // knife
        revoke_at(' \
   a_remove_takes_the_key_from_every_site_it_opens
# SC25 a jump file that still holds the removed key leaves the hop on while another key is live
sc '    if (none_left || jump_failed) && site.hop_on && host.hop_off(held, code).is_err() {' \
   '    if (none_left || (jump_failed && false)) && site.hop_on && host.hop_off(held, code).is_err() { // knife' \
   a_remove_that_cannot_write_the_jump_file_still_disconnects_and_turns_the_hop_off
# SC26 a member word from the command line goes into the log as it is
sc '        shaped(member, code_ok(member)),' \
   '        shaped(member, code_ok(member) || true), // knife' \
   a_log_line_writes_only_words_in_their_shape
# SC27 a stopped container is not said
sc '        Ok(None) => done.ct_skipped += 1,' \
   '        Ok(None) => done.ct_skipped += 0, // knife' \
   a_remove_says_when_a_container_was_not_running
# SC28 after a failed jump file the container's file is skipped
sc '    match ct_in_turn(host, held, site.vmid, code) {' \
   '    match if jump_failed { Ok(None) } else { ct_in_turn(host, held, site.vmid, code) } { // knife' \
   a_remove_that_cannot_write_the_jump_file_still_disconnects_and_turns_the_hop_off
# SC29 a site whose record names another tenant is judged with this roster
sc '        Ok(Some(s)) if s.tenant == tenant => s,' \
   '        Ok(Some(s)) if s.tenant == tenant || !s.tenant.is_empty() => s, // knife' \
   a_remove_leaves_a_site_of_another_tenant_to_a_person
# SC30 a fingerprint not in its shape goes into the log as it is
sc '        shaped(fp, fp_shaped(fp)),' \
   '        shaped(fp, fp_shaped(fp) || true), // knife' \
   a_log_line_writes_only_words_in_their_shape
# CL1 add without --ticket goes on with a ticket of its own
sc '                ticket: take("ticket").ok_or("ticket_missing")?.to_owned(),' \
   '                ticket: take("ticket").unwrap_or("R-0123456789abcdef").to_owned(), // knife' \
   the_command_line_takes_only_its_own_words
# CL2 a word add does not take is taken
sc '            if !only(&all) {' \
   '            if !only(&all) && false { // knife' \
   the_command_line_takes_only_its_own_words
# CL3 a flag given twice: the first one wins
sc '            if flags.iter().any(|(n, _)| *n == name) {' \
   '            if flags.iter().any(|(n, _)| *n == name) && false { // knife' \
   the_command_line_takes_only_its_own_words
# CL4 remove takes another flag
sc '            if !only(&["by"]) {' \
   '            if !only(&["by"]) && false { // knife' \
   the_command_line_takes_only_its_own_words
# CL5 a private key file is read as a key
sc '    if private.iter().any(|p| text.contains(p)) {' \
   '    if private.iter().any(|p| text.contains(p)) && false { // knife' \
   a_key_file_holds_one_public_key
# CL6 the fingerprint is taken from --expect-fp, not from the key
sc '    let fingerprint = crate::gate::fingerprint(&key.blob);' \
   '    let fingerprint = if key.blob.is_empty() { String::new() } else { expect_fp.to_owned() }; // knife' \
   the_command_line_adds_with_the_hosts_own_fingerprint
# CL7 an operation id of another shape is read as a time
sc '        digits(0..8) && b.get(8) == Some(&b'"'"'T'"'"') && digits(9..15) && b.get(15) == Some(&b'"'"'Z'"'"');' \
   '        (digits(0..8) && b.get(8) == Some(&b'"'"'T'"'"') && digits(9..15) && b.get(15) == Some(&b'"'"'Z'"'"')) || !b.is_empty(); // knife' \
   the_command_reads_its_clock_tenants_and_files_in_their_shape
# CL8 any line of the internal tenants file counts as a tenant
sc '        .filter(|l| aib_cloud::site::valid_code(l))' \
   '        .filter(|l| !l.is_empty() || aib_cloud::site::valid_code(l)) // knife' \
   the_command_reads_its_clock_tenants_and_files_in_their_shape
# CL9 a key file one byte over its cap is read
sc '    if s.len() as u64 > max {' \
   '    if s.len() as u64 > max + 1 { // knife' \
   the_command_reads_its_clock_tenants_and_files_in_their_shape
# CL10 a stdin left open is taken as an empty key file
sc '        .unwrap_or(Err("key_file_slow"))' \
   '        .unwrap_or(Ok(String::new())) // knife' \
   the_key_is_read_in_time_from_a_regular_file_and_a_sheet_needs_the_internal_list
# CL11 a folder or a device is read as a key file
sc '    if !f.metadata().is_ok_and(|m| m.is_file()) {' \
   '    if !f.metadata().is_ok_and(|m| m.is_file()) && false { // knife' \
   the_key_is_read_in_time_from_a_regular_file_and_a_sheet_needs_the_internal_list
# CL12 no internal tenants' file is taken as none of them
sc '        (aib_cloud::sshkeyplan::Ticket::Sign(_), None) => {' \
   '        (aib_cloud::sshkeyplan::Ticket::Sign(_), None) if false => { // knife' \
   the_key_is_read_in_time_from_a_regular_file_and_a_sheet_needs_the_internal_list
# LW1 the key file is not read before the host lock (red on key_not_read_before_the_lock: the add is not done)
sc '        Asked::Add { key_file, .. } => Some((at.read_key)(key_file)),' \
   '        Asked::Add { .. } => None, // knife' \
   the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one
# LW2 a remove does not wait for a busy lock (red on remove_did_not_wait)
sc '        Asked::Remove { .. } => REMOVE_LOCK_TRIES,' \
   '        Asked::Remove { .. } => REMOVE_LOCK_TRIES * 0, // knife' \
   the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one
# LW3 any refusal of the lock is waited for (red on a_cut_off_holder_was_waited_for: 60 waits, then unread all the same)
sc '            (Err(e), None) if crate::opstore::busy(&e) && waited < tries => {' \
   '            (Err(e), None) if !e.is_empty() && waited < tries => { // knife' \
   the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one
# LW4 a live holder's refusal is not told from the others (red first on busy_add_not_refused: a busy add says unread:host_lock)
python3 -I scripts/knife.py crates/aib-cloud-host/src/opstore.rs \
  '    refusal.starts_with(BUSY)' \
  '    refusal.starts_with(BUSY) && refusal.is_empty() // knife' \
  --expect-fail "sshkeycmd::tests::the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one" \
  -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "sshkeycmd::tests::the_command_reads_the_key_off_the_lock_and_a_remove_waits_for_a_busy_one"
