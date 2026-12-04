#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# MC1-MC32, MG1-MG3 (MC28-MC32 b-2 pressure, 3e53b ANS-tenant-aware-leaks, ebab8 21:18) (MC20-MC26 / MG: ebab8 20:43 第 3 項 the mask book and the gate's mask line, 3e53b r6 N6), MC7 / MC9 / MC10 / MC11 retired with the hookscript path (ebab8 20:16) (6770f 12-04, PLAN ct-mask-silent-fail r1; Andy 20:0x 甲): the host's root measures every site CT
# from outside and writes the verdict down; a CT with no hook line, gone, or unmasked is a failure, not silence;
# the snippet always exits 0; only the mask's own snippet is not drift. Each knife must turn its test red.
# Run from the repo root.
set -euo pipefail
mc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/maskcheck.rs "$1" "$2" \
         --expect-fail "maskcheck::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "maskcheck::tests::$3"; }
mm() { python3 -I scripts/knife.py crates/aib-cloud/src/mask.rs "$1" "$2" \
         --expect-fail "maskcheck::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "maskcheck::tests::$3"; }
# b-2: knives on maskcmd.rs or mask.rs whose test is in maskcmd's own tests ($1 = file under crates/)
mk() { python3 -I scripts/knife.py "crates/$1" "$2" "$3" \
         --expect-fail "maskcmd::tests::$4" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "maskcmd::tests::$4"; }
mg() { python3 -I scripts/knife.py crates/aib-cloud-host/src/gate.rs "$1" "$2" \
         --expect-fail "gate::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin ez2-host-gate "gate::tests::$3"; }
# MC1 a CT whose configuration is gone is measured as if it were there
mc '        return Verdict::Fail("ct_missing");' \
   '        return Verdict::Stopped;' a_ct_without_the_hook_or_gone_is_a_failure_not_silence
# MC2 a CT without the hook line is measured anyway (f163c r0 L1)
mc '        return Verdict::Fail("hook_missing");' \
   '        return Verdict::Masked(1);' a_ct_without_the_hook_or_gone_is_a_failure_not_silence
# MC3 a hook line under a snapshot counts as the CT's own
mc "        .take_while(|l| !l.starts_with('['))" \
   "        .take_while(|l| !l.is_empty() || l.is_empty())" a_ct_without_the_hook_or_gone_is_a_failure_not_silence
# MC4 a status other than stopped or running is taken as running
mc '        Ok("status: stopped") => return Verdict::Stopped,' \
   '        Ok("status: stopped") | Ok("weird") => return Verdict::Stopped,' measured_by_the_host_masked_unmasked_and_stopped
# MC5 the user namespaces are not read and tried (an open CT passes)
mc '        Err(why) => Verdict::Fail(code_of(&why)),' \
   '        Err(_why) => Verdict::Masked(covers),' measured_by_the_host_masked_unmasked_and_stopped
# MC6 removed sites are measured (ct_missing forever)
mc '            if rec.get("removed").is_some()' \
   '            if rec.get("removed").is_some() && false' which_cts_records_and_hooked_configs_not_removed_or_archived
# MC8 a link where the CT's folder goes is written through
mc '            Ok(m) if m.file_type().is_dir() && m.uid() == uid && m.mode() & 0o022 == 0 => Ok(()),' \
   '            Ok(m) if (m.file_type().is_dir() || m.file_type().is_symlink()) && m.uid() == uid && m.mode() & 0o022 == 0 => Ok(()),' the_result_is_one_line_in_a_real_folder_and_status_reads_it
# MC12 running CTs with neither a record nor a hook are not measured (ebab8 20:11, f163c r1 L2)
mc '    let mut out: BTreeSet<u32> = running.iter().copied().collect();' \
   '    let mut out: BTreeSet<u32> = running.iter().copied().filter(|_| false).collect();' which_cts_records_and_hooked_configs_not_removed_or_archived
# MC13 a folder that is not root's own, or that others can write, is written into (3e53b 3003f79170 L2)
mc '            Ok(m) if m.file_type().is_dir() && m.uid() == uid && m.mode() & 0o022 == 0 => Ok(()),' \
   '            Ok(m) if m.file_type().is_dir() && (true || m.uid() == uid && m.mode() & 0o022 == 0) => Ok(()),' the_result_is_one_line_in_a_real_folder_and_status_reads_it
# MC14 a site record that cannot be read is skipped without a word (3e53b N3)
mc '                unreadable += 1;' \
   '                unreadable += 0;' which_cts_records_and_hooked_configs_not_removed_or_archived
# MC15 the boot preparation runs after the guests, or can fail the boot (3e53b / ebab8 20:16)
mm 'Before=pve-guests.service\n' \
   'After=pve-guests.service\n' boot_preparation_never_holds_up_the_host_and_no_hookscript
# MC16 the boot preparation can run before /etc/pve is there (3e53b r3 L4)
mm 'After=pve-cluster.service local-fs.target\n' \
   'After=local-fs.target\n' boot_preparation_never_holds_up_the_host_and_no_hookscript
# MC17 a configuration that cannot be read is not told apart (ebab8 20:30)
mc '    if why.starts_with("conf:") {' \
   '    if why.starts_with("conf:") && false {' boot_preparation_never_holds_up_the_host_and_no_hookscript
# MC18 a failed preparation is hidden from systemd (f163c r5 L1)
mm 'ExecStart=/usr/bin/timeout 300 ' \
   'ExecStart=-/usr/bin/timeout 300 ' boot_preparation_never_holds_up_the_host_and_no_hookscript
# MC19 the guests are made to wait on the preparation succeeding (f163c r5 L1)
mm 'WantedBy=multi-user.target\n' \
   'WantedBy=multi-user.target\nRequiredBy=pve-guests.service\n' boot_preparation_never_holds_up_the_host_and_no_hookscript
# MC20 the guests are made to wait on the preparation's start (3e53b r6 N6)
mm 'Before=pve-guests.service\n' \
   'Before=pve-guests.service\nRequisite=pve-cluster.service\n' boot_preparation_never_holds_up_the_host_and_no_hookscript
# MC21 the book is written into a folder others can write, or not the writer's own (ebab8 20:43 第 3 項)
mc '        Ok(m) if m.file_type().is_dir() && m.uid() == uid && m.mode() & 0o022 == 0 => {}' \
   '        Ok(m) if m.file_type().is_dir() && (true || m.uid() == uid && m.mode() & 0o022 == 0) => {}' the_round_is_one_book_the_gate_reads_whole_or_not_at_all
# MC22 the book's folder is followed through a link
mc '    match fs::symlink_metadata(dir) {' \
   '    match fs::metadata(dir) {' the_round_is_one_book_the_gate_reads_whole_or_not_at_all
# MC23 a fail code not of FAIL_CODES is read as a verdict
mm '            ["mask", ct, "fail", code] if FAIL_CODES.contains(&code) => {' \
   '            ["mask", ct, "fail", code] if !code.is_empty() => {' the_round_is_one_book_the_gate_reads_whole_or_not_at_all
# MC24 `ok 0` is read as masked
mm '            ["mask", ct, "ok", n] if n.parse::<usize>().ok().is_some_and(|n| n > 0) => {' \
   '            ["mask", ct, "ok", n] if n.parse::<usize>().ok().is_some_and(|_| true) => {' the_round_is_one_book_the_gate_reads_whole_or_not_at_all
# MC25 a CT named twice is read (the last word wins)
mm '        if out.iter().any(|(c, _)| *c == ct) {' \
   '        if out.iter().any(|(c, _)| *c == ct) && false {' the_round_is_one_book_the_gate_reads_whole_or_not_at_all
# MC26 the book's file is not renamed over (a reader can meet half a round)
mc '    fs::rename(&tmp, dir.join(mask::BOOK_NAME)).map_err(|e| at(&tmp, e))' \
   '    fs::copy(&tmp, dir.join(mask::BOOK_NAME)).map(|_| ()).map_err(|e| at(&tmp, e))' the_round_is_one_book_the_gate_reads_whole_or_not_at_all
# MC27 every round writes the same spare name: two rounds at once, one fails (3e53b faabe75b80 N1)
mc '    let tmp = dir.join(format!("{}.new.{}", mask::BOOK_NAME, std::process::id()));' \
   '    let tmp = dir.join(format!("{}.new", mask::BOOK_NAME));' the_round_is_one_book_the_gate_reads_whole_or_not_at_all
# MC28 the host-wide pressure files are not asked for (b-2, 3e53b ANS-tenant-aware-leaks)
mk aib-cloud-host/src/maskcmd.rs '        add(&format!("proc/{name}"), Some("psi0"));' \
   '        add(&format!("proc/{name}"), None);' the_points_to_cover_are_worked_out_from_the_ct_s_tree
# MC29 memory pressure left out of the list
mk aib-cloud/src/mask.rs 'pub const PROC_PSI: &[&str] = &["pressure/io", "pressure/memory"];' \
   'pub const PROC_PSI: &[&str] = &["pressure/io"];' the_points_to_cover_are_worked_out_from_the_ct_s_tree
# MC30 the pressure cover is prepared empty (a reader that parses it breaks) instead of the zero text
mk aib-cloud-host/src/maskcmd.rs '    file(&new.join("psi0"), mask::PSI_ZERO)?;' \
   '    file(&new.join("psi0"), "")?;' prepared_files_are_readable_by_all_and_rebuilt_whole
# MC31 a CT whose only open point is a pressure file is told apart from no mask (needs a restart)
mc '        if psi_only_uncovered(&measured) {' \
   '        if false && psi_only_uncovered(&measured) {' measured_by_the_host_masked_unmasked_and_stopped
# MC32 a pressure point covered by something else (lxcfs over ours) is called "restart" (f163c / 3e53b L1)
mc '        .and_then(|rest| rest.strip_suffix(" is not covered"))' \
   '        .and_then(|rest| rest.split(" is ").next())' measured_by_the_host_masked_unmasked_and_stopped
# MG1 a site the book does not name, or a book out of shape, is shown as masked
mg '        None => format!("mask {domain} none\n"),' \
   '        None => format!("mask {domain} ok 0\n"),' the_owners_site_list_says_which_sites_may_be_archived
# MG2 one CT's verdict is given to another site
mg '    match b.iter().find(|(c, _)| *c == vmid) {' \
   '    match b.iter().find(|(c, _)| *c == vmid || true) {' the_owners_site_list_says_which_sites_may_be_archived
# MG3 a book that is gone, stale or out of shape is shown grey, not red (f163c faabe75b80 M1)
mg '        return format!("mask {domain} unread\n");' \
   '        return format!("mask {domain} none\n");' the_owners_site_list_says_which_sites_may_be_archived
