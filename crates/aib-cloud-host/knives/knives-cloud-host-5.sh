#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# The "aib-cloud-host command knives" step of aibd.yml's cloud-host-knives job, moved here word for word (519d0 11-15
# 08:08, f1fae BLOCKER-aibd-yml-500kb: GitHub creates no run for a workflow file past 500 KB,
# and these two steps were about 255 KB of it). aib-xtask knife-anchors reads crates/*/knives/*.sh,
# so every knife here is still checked. Run from the repo root; -eo pipefail is what
# GitHub's `shell: bash` gave the step when it was inline.
set -eo pipefail
set -eu
hk() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aib-cloud-host --locked "$4"; }
# site scheduler: the change is not read back with its own reading
hk sitescheduler.rs '                other => Err(format!("cron_not_in_place_after: {}", other.word())),' \
   '                _ => Ok(()), // knife' \
   apply_reads_back_with_its_own_reading_not_only_the_installs
# site scheduler: a customer's key may approve it
hk opstore.rs '    "site.login-link",' '    "site.login-link", "site.scheduler", // knife' \
   a_customer_key_cannot_approve_it
# site scheduler: a usage error is not 64
hk sitescheduler.rs '            return Ok(64);' '            return Err(e); // knife' \
   a_usage_error_is_64_and_never_a_mode
# edge cf-only (E6 C3, S4): a fetched list that fails the check is swapped for the built-in one
hk edgecmd.rs '        cfonly::parse_ranges(&text).map_err(|e| format!("{}: {e}", cfonly::SOURCE_URL))?' \
   '        cfonly::parse_ranges(&text).or_else(|_| Ok::<_, String>(known.clone()))? // knife' \
   a_bad_or_missing_fetch_is_refused_not_replaced
# edge cf-only (E6 C3, S4; c477a L1): a fetched list that differs from the built-in one gives steps without --accept-diff
hk edgecmd.rs '    if needs_ack && !opts.accept_diff {' \
   '    if needs_ack && !opts.accept_diff && false { // knife' \
   a_changed_list_needs_accept_diff
# S18 (E10 6.1, 7b81e 11-13): the script is not told whose crontab to read
hk siteusercron.rs '            &["sh", "-c", usercron::S18_SCRIPT, "sh", &spec.code],' \
   '            &["sh", "-c", usercron::S18_SCRIPT, "sh"], // knife' \
   s18_runs_one_script_in_the_sites_container_as_its_user
# E10 7.6 cache flush, the host side
# CF7 no Cloudflare key on the host reads as a failure instead of cf_skipped
hk cachecmd.rs '        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(CF_SKIPPED),' \
   '        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("no key".to_owned()), // knife' \
   no_key_on_the_host_skips_cloudflare_and_is_not_a_failure
# CF8 the page cache plugin is cleared without asking whether it is there
hk cachecmd.rs '        return "absent";' '        let _ = "absent"; // knife' \
   a_page_cache_plugin_that_is_not_active_is_left_alone
# CF9 a customer key may not approve a cache clear
hk opstore.rs '    "site.cache-flush",' '    "site.cache-flush-not", // knife' \
   the_customer_clear_is_journaled_as_the_customer_keys_and_never_blocks
# CF10 (33e28 L2) a plugin list WordPress did not give reads as "absent", not "failed"
hk cachecmd.rs '        Err(_) => return "failed",' '        Err(_) => return "absent", // knife' \
   a_plugin_list_that_cannot_be_read_is_failed_not_absent
# CF11 (33e28 L1) the last clear of the site is not waited for
hk cachecmd.rs '    next.checked_sub(now).filter(|left| *left > 0)' \
   '    next.checked_sub(now).filter(|left| *left > 0 && false) // knife' \
   a_second_clear_of_a_site_inside_the_gap_is_refused_before_anything_runs
# CF12 (33e28 L1) the gap is not asked before the clear runs
hk cachecmd.rs '            if let Some(left) = wait_left(&lasts, &gate_on, now) {' \
   '            if let Some(left) = wait_left(&lasts, &gate_on, now).filter(|_| false) { // knife' \
   a_second_clear_of_a_site_inside_the_gap_is_refused_before_anything_runs
# EG1 (DESIGN-ez2-host-serial-mvp r1.1 §1, 3e53b M3) a role not in the Ez2.PAGE table is let in
hk gate.rs '    if !ROLES.contains(&role) {' \
   '    if false && !ROLES.contains(&role) { // knife' \
   an_unknown_role_or_customer_name_is_refused
# EG2 (90856 13) a customer name with / or . reads another customer's table
hk gate.rs "            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')" \
   "            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'/' || b == b'.') // knife" \
   an_unknown_role_or_customer_name_is_refused
# EG3 (90856 13) a table not root's is read
hk gate.rs '        kind_ok && m.uid() == rule.owner_uid && m.mode() & 0o022 == 0' \
   '        kind_ok && { let _ = rule; m.mode() & 0o022 == 0 } // knife' \
   a_table_not_kept_safe_refuses_everything
# EG4 (90856 13) a table or folder others can write is read
hk gate.rs '        kind_ok && m.uid() == rule.owner_uid && m.mode() & 0o022 == 0' \
   '        kind_ok && m.uid() == rule.owner_uid // knife' \
   a_table_not_kept_safe_refuses_everything
# EG5 (90856 13) a link in place of the table is followed
hk gate.rs '    let before = std::fs::symlink_metadata(&path).ok()?;' \
   '    let before = std::fs::metadata(&path).ok()?; // knife' \
   a_table_not_kept_safe_refuses_everything
# EG6 (90856 13) one vmid under two codes is taken
hk gate.rs '            || out.iter().any(|c| shares(c, &ct) || c.domain == ct.domain)' \
   '            || out.iter().any(|c| c.code == ct.code || c.domain == ct.domain) // knife' \
   a_table_not_kept_safe_refuses_everything
# EG7 (90856 12) an action with more words is taken
hk gate.rs '        ["status"] => Some(Action::Status),' \
   '        ["status", ..] => Some(Action::Status), // knife' \
   another_customers_code_answers_like_one_that_does_not_exist
# EG8 (N1 / M7) the disk answer names the vmid
hk gate.rs '                    Ok((used, size)) => out.push_str(&format!("{} {used} {size}\n", c.code)),' \
   '                    Ok((used, size)) => out.push_str(&format!("{} {used} {size}\n", c.vmid)), // knife' \
   a_customer_sees_its_own_containers_by_code_only
# EG9 (3e53b M1) the audit line is not written
hk gate.rs '    if !log(&audit_line(customer, role, cert, bind, &a, Some(rc))) {' \
   '    if { let _ = audit_line(customer, role, cert, bind, &a, Some(rc)); false } { // knife' \
   every_run_writes_one_audit_line_before_it_answers
# EG10 (3e53b M1) a refusal is not recorded
hk gate.rs '    if !log(&audit_line(customer, role, cert, bind, &a, Some(rc))) {' \
   '    if a.action != "refused" && !log(&audit_line(customer, role, cert, bind, &a, Some(rc))) { // knife' \
   every_run_writes_one_audit_line_before_it_answers
# EG11 (3e53b M1) an answer goes out when its line could not be written
hk gate.rs '        return refused(); // M1: no line, no answer' \
   '        let _ = 0; // knife' \
   every_run_writes_one_audit_line_before_it_answers
# EG12 (3e53b L1) the folder above the tables is not checked
hk gate.rs '    let parent_ok = dir.parent().is_some_and(safe_dir);' \
   '    let parent_ok = true; // knife' \
   a_table_not_kept_safe_refuses_everything
# EG13 (3e53b M2) another table not kept safe is skipped instead of refusing
hk gate.rs '        let theirs = read_table(dir, other, rule)?;' \
   '        let Some(theirs) = read_table(dir, other, rule) else { continue }; // knife' \
   a_table_not_kept_safe_refuses_everything
# EG14 (3e53b M2, 90856) one vmid in two customers' tables is shown to both
hk gate.rs '        if theirs.iter().any(|t| mine.iter().any(|m| shares(m, t))) {' \
   '        if theirs.iter().any(|t| mine.iter().any(|m| m.code == t.code && shares(m, t))) { // knife' \
   a_table_not_kept_safe_refuses_everything
# EG15 (design 3pass D) a serial bound to another key lets that key in
hk gate.rs '            Ok(_) if self.held(code).as_deref() == Some(key_fp) => Bound::Same,' \
   '            Ok(_) if self.held(code).is_some() => Bound::Same, // knife' \
   the_first_key_to_log_in_with_a_serial_keeps_it
# EG16 (design 3pass D) a certificate without a serial code is let in
hk gate.rs '        None => "none",' \
   '        None => "same", // knife' \
   the_first_key_to_log_in_with_a_serial_keeps_it
# EG17 (90856 14:48/14:50) binding overwrites instead of failing when the name exists
hk gate.rs '        let linked = wrote.and_then(|()| std::fs::hard_link(&tmp, self.dir.join(code)));' \
   '        let linked = wrote.and_then(|()| std::fs::rename(&tmp, self.dir.join(code))); // knife' \
   keys_racing_for_one_serial_bind_exactly_one
# EG18 (3e53b M1, 6770f 14:48) a serial is bound before its intent line is written
hk gate.rs '        if !log(&audit_line(customer, role, cert, "intent", &intent, None)) {' \
   '        if { let _ = audit_line(customer, role, cert, "intent", &intent, None); false } { // knife' \
   a_serial_book_not_kept_safe_refuses
# EG19 (design 3pass D) the serial book's folder is not checked
hk gate.rs '        self.dir.parent().is_some_and(|p| self.kept(p, true)) && self.kept(self.dir, true)' \
   '        self.dir.parent().is_some_and(|p| self.kept(p, true)) // knife' \
   a_serial_book_not_kept_safe_refuses
# EG20 (design 3pass D) a serial line others may read is trusted
hk gate.rs '            kind_ok && m.uid() == self.owner_uid && m.mode() & 0o077 == 0' \
   '            kind_ok && m.uid() == self.owner_uid && m.mode() & 0o022 == 0 // knife' \
   a_serial_book_not_kept_safe_refuses
# EG21 (3e53b r2 N7) the audit line does not say which CA signed
hk gate.rs '            c.ca_fp.clone(),' \
   '            "-".to_owned(), // knife' \
   every_run_writes_one_audit_line_before_it_answers
# EG22 (3e53b r2 N7) a certificate field is skipped, so the CA read is the wrong field
hk gate.rs '    r.string()?; // reserved' \
   '    // knife' \
   the_certificate_sshd_accepted_is_read_from_the_auth_file
# EG23 (3e53b 主機套用單審稿) a code the sheet never bound lets a key in
hk gate.rs '            Bound::Free => "serial_unknown",' \
   '            Bound::Free => "same", // knife' \
   only_a_code_the_sheet_bound_lets_anyone_in
# EG24 (same review) a certificate longer than 7 days + 5 minutes is taken
hk gate.rs '        Some((c, _)) if c.valid_before.saturating_sub(c.valid_after) > MAX_LIFE => "life_too_long",' \
   '        Some((c, _)) if c.valid_before.saturating_sub(c.valid_after) > MAX_LIFE * 1000 => "life_too_long", // knife' \
   only_a_code_the_sheet_bound_lets_anyone_in
# EG25 (3e53b 12-02 L2 on c2f0b's bind fix) the installed gate binds a first login
hk gate.rs '            bind_new: false, // live entry: a first login binds nothing' \
   '            bind_new: true, // knife' \
   the_installed_gate_binds_no_first_login
# EG26 (f163c 12-02 L3) the entry writes its own bind_new back
hk ez2gate.rs '        serials: gate::Serials::live(me),' \
   '        serials: gate::Serials { bind_new: true, ..gate::Serials::live(me) }, // knife' \
   the_installed_entry_takes_the_live_book
# EG27 (f163c 12-02 L1) the temporary name loses the process count
hk gate.rs '    format!(".tmp-{}-{n}-{nanos}", std::process::id())' \
   '    { let _ = n; format!(".tmp-{}-{nanos}", std::process::id()) } // knife' \
   two_binds_on_one_clock_reading_get_two_temporary_names
# TC1 (PLAN-ez2-testcode-min §1, 6770f 14:54) the test certificate carries an extension (pty, forwarding…)
hk testcode.rs '    put(&mut c, b""); // extensions: none' \
   '    put(&mut c, b"\0\0\0\x0apermit-pty\0\0\0\0"); // knife' \
   the_test_code_is_two_plain_certificates_from_one_dropped_ca
# TC2 (PLAN §1) the certificates start now, so a host clock a little behind refuses them
hk testcode.rs '            valid_after: now.saturating_sub(SKEW),' \
   '            valid_after: { let _ = SKEW; now }, // knife' \
   the_test_code_is_two_plain_certificates_from_one_dropped_ca
# TC3 (90856 14:55) the short certificate lives a week, so expiry cannot be seen today
hk testcode.rs '    let ten_min = line(&cert(1, TEN_MIN), "test-10m");' \
   '    let ten_min = line(&cert(1, { let _ = TEN_MIN; WEEK }), "test-10m"); // knife' \
   the_test_code_is_two_plain_certificates_from_one_dropped_ca
# TC4 (PLAN §1) a key that is not ed25519 is signed
hk testcode.rs '    (blob.len() == 51 && blob[..19] == ed_blob(&pk)[..19]).then_some(pk)' \
   '    Some(pk) // knife' \
   only_an_ed25519_public_key_line_and_a_known_principal_are_taken
# TC5 (3e53b M3) a principal with a role the host does not know is signed
hk testcode.rs '                && ROLES.contains(r)' \
   '                && !r.is_empty() // knife' \
   only_an_ed25519_public_key_line_and_a_known_principal_are_taken
# TC6 (6770f 14:54) the fingerprint printed for the host sheet is not the CA that signed
hk testcode.rs '        ca_fp: fingerprint(&ca_blob),' \
   '        ca_fp: fingerprint(&ed_blob(user)), // knife' \
   the_test_code_is_two_plain_certificates_from_one_dropped_ca
# PL1 (ebab8 11-30 甲) a second plan line in the table is taken
hk gate.rs '            if plan.bytes.is_some() {' \
   '            if plan.bytes.is_some() && false { // knife' \
   a_table_not_kept_safe_refuses_everything
# PL2 (same) a plan with a sign or not plain digits is taken
hk gate.rs '    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {' \
   '    if s.is_empty() { // knife' \
   a_table_not_kept_safe_refuses_everything
# PL3 (same) a plan of 0 bytes is taken
hk gate.rs '    s.parse().ok().filter(|v| *v > 0)' \
   '    s.parse().ok() // knife' \
   a_table_not_kept_safe_refuses_everything
# PL4 (same; Andy 23:0x plan tab) the plan answer leaves out the plan the table names
hk gate.rs '                Some(p) => out.push_str(&format!("plan {p}\n")),' \
   '                Some(p) => { let _ = p; out.push_str("plan none\n") } // knife' \
   the_plan_answer_says_what_the_table_names
