#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# LT1-LT21, LG1-LG20 (6770f 12-05, PLAN-host-login-gate-6770f-1205 r1 parts 1 and 2; SPEC-host-login-ticket-3e53b-1205 §6): every refusal of the
# root login run ticket (format, both signatures, host, time, count, the runs file, mode, the verdict) is bitten by its own test.
# Each knife must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
# slice 3 commit 1 (08de5 12-06): the ticket code moved to crates/aib-login-ticket unchanged; anchors as before.
lt() { python3 -I scripts/knife.py crates/aib-login-ticket/src/lib.rs "$1" "$2" \
         --expect-fail "tests::$3" \
         -- cargo test -p aib-login-ticket --locked --lib "tests::$3"; }
# LT1 any version is taken (v2 since slice 3 c8: a v1 ticket is malformed)
lt '    if v[0] != VERSION' '    if false' malformed_texts_are_refused_before_any_signature
# LT2 any rid is taken
lt '        || !rid_ok(v[1])' '        || (false && !rid_ok(v[1]))' malformed_texts_are_refused_before_any_signature
# LT3 a text without its last newline is taken
lt "let body = text.strip_suffix('\\n').ok_or(Reason::Malformed)?;" "let body = text.strip_suffix('\\n').unwrap_or(text); // knife" \
   malformed_texts_are_refused_before_any_signature
# LT4 a host named twice is taken
lt '.all(|h| host_name_ok(h) && seen.insert(h.as_str()))' '.all(|h| { let _ = seen.insert(h.as_str()); host_name_ok(h) })' \
   malformed_texts_are_refused_before_any_signature
# LT5 any ticket life is taken
lt 'if !(TTL_MIN..=TTL_MAX).contains(&ttl) ||' 'if (false && !(TTL_MIN..=TTL_MAX).contains(&ttl)) ||' ttl_is_held_between_1200_and_3600
# LT6 any max is taken
lt '|| !(1..=u64::from(MAX_DEFAULT)).contains(&max)' '|| (false && !(1..=u64::from(MAX_DEFAULT)).contains(&max))' max_is_between_1_and_32
# LT7 a wire past the cap is parsed
lt 'if wire.len() > WIRE_MAX {' 'if false && wire.len() > WIRE_MAX {' wire_shape_is_three_base64url_parts_under_the_cap
# LT8 the P-256 signature is not checked
lt 'keys.p256.verify(&text, &sig).map_err(|_| Reason::BadP256)?;' 'let _ = keys.p256.verify(&text, &sig); // knife' \
   a_signature_by_another_owner_refuses_on_each_half
# LT9 the ML-DSA signature is not checked
lt 'if !keys.mldsa.verify(&text, CTX, &ml) {' 'if false && !keys.mldsa.verify(&text, CTX, &ml) {' \
   mldsa_one_byte_off_refuses
# LT10 the ML-DSA context is not ours
lt 'if !keys.mldsa.verify(&text, CTX, &ml) {' 'if !keys.mldsa.verify(&text, b"other", &ml) {' \
   mldsa_with_another_context_refuses
# LT11 a host not named is let in
lt 'if !t.hosts.iter().any(|h| h == me) {' 'if false && !t.hosts.iter().any(|h| h == me) {' host_not_in_list_refuses
# LT12 a ticket before its time is let in
lt 'if now.saturating_add(SKEW) < t.nbf {' 'if false && now.saturating_add(SKEW) < t.nbf {' time_edges_with_the_120_second_skew
# LT13 an expired ticket is let in
lt 'if now > t.exp.saturating_add(SKEW) {' 'if false && now > t.exp.saturating_add(SKEW) {' time_edges_with_the_120_second_skew
# LT14 connections past max are let in
lt 'if count > t.max {' 'if false && count > t.max {' counts_go_up_to_max_and_a_broken_file_is_not_a_fresh_start
# LT15 a runs file that cannot be read starts the count again (replay)
lt 'Some(s) => parse_run_file(s).ok_or(Reason::CountUnusable)?.1,' 'Some(s) => parse_run_file(s).map_or(0, |x| x.1),' \
   counts_go_up_to_max_and_a_broken_file_is_not_a_fresh_start
# LT16 an unreadable runs file is cleared (its count lost)
lt 'parse_run_file(content).is_some_and(|(exp, _)|' 'parse_run_file(content).map_or(true, |(exp, _)|' \
   run_files_are_cleared_only_a_day_after_their_ticket_ended
# LT17 enforce mode runs a refused login
lt $'        (Err(r), Mode::Enforce) => Verdict {\n            run: false,' $'        (Err(r), Mode::Enforce) => Verdict {\n            run: true,' \
   decide_runs_everything_in_log_and_only_green_in_enforce
# LT18 any word in the mode file enforces
lt 'Some("enforce") => Mode::Enforce,' 'Some(_) => Mode::Enforce,' mode_is_log_unless_the_file_says_enforce
# LT19 an empty ticket is not told apart from a malformed one
lt 'let wire = wire.filter(|w| !w.is_empty()).ok_or(Reason::NoTicket)?;' 'let wire = wire.ok_or(Reason::NoTicket)?;' \
   no_ticket_is_its_own_reason
# LT20 a key file with a wrong fingerprint is used
lt '|| hex(&Sha256::digest(&bytes)) != fp' '|| (false && hex(&Sha256::digest(&bytes)) != fp)' \
   key_files_must_be_one_line_of_the_right_kind_and_fingerprint
# LT21 the ML-DSA wrapper says yes to anything well-formed (NIST's two failing vectors must fail)
python3 -I scripts/knife.py crates/aib-login-ticket/src/mldsa.rs \
  '        self.0.verify_with_context(message, context, &sig)' \
  '        { let _ = self.0.verify_with_context(message, context, &sig); true } // knife' \
  --expect-fail "mldsa::tests::nist_acvp_sigver_vectors_give_nists_answers" \
  -- cargo test -p aib-login-ticket --locked --lib "mldsa::tests::nist_acvp_sigver_vectors_give_nists_answers"
# LG1-LG20 (part 2): the gate around the ticket (login_gate.rs). No knife on the flock itself: without it the
# parallel test fails only when two threads meet, which a knife may not rely on; the test stays.
lg() { python3 -I scripts/knife.py crates/aib-cloud-host/src/login_gate.rs "$1" "$2" \
         --expect-fail "login_gate::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin ez2-login-gate "login_gate::tests::$3"; }
# LG1 the ticket stays in the environment of what runs
lg '    c.env_remove(TICKET_ENV);' '    c.env_remove("NOT_THE_TICKET"); // knife' the_ticket_is_dropped_from_the_environment_of_whatever_runs
# LG2 the built-in sftp literals go to bash
lg 'if SFTP_LITERALS.contains(&c) || extra' 'if (false && SFTP_LITERALS.contains(&c)) || extra' sftp_literals_go_to_the_sftp_server_and_anything_else_to_bash
# LG3 the literals file is not used
lg '|| extra_sftp.iter().any(|l| l == c) {' '|| (false && extra_sftp.iter().any(|l| l == c)) {' sftp_literals_go_to_the_sftp_server_and_anything_else_to_bash
# LG4 a command of blanks runs
lg '    let c = command.filter(|c| !c.trim().is_empty())?;' '    let c = command.filter(|c| !c.is_empty())?;' no_command_is_refused_in_both_modes_even_with_a_good_ticket
# LG5 a runs file that is a link is followed
lg $'        .mode(0o600)\n        .custom_flags(nix::libc::O_NOFOLLOW)' $'        .mode(0o600)\n        .custom_flags(0)' a_runs_file_that_is_a_link_is_not_followed
# LG6 young runs files are cleared and old ones kept
lg 'read(&p).is_some_and(|c| login_ticket::run_file_stale(&c, now))' 'read(&p).is_some_and(|c| !login_ticket::run_file_stale(&c, now))' \
   runs_files_a_day_past_their_end_are_cleared_and_younger_ones_kept
# LG7 the log never rotates
lg 'map_or(0, |m| m.len()) < LOG_MAX {' 'map_or(0, |m| m.len()) < u64::MAX {' the_log_rotates_at_one_mebibyte_and_keeps_three
# LG8 a missing ticket is not told apart
lg '        (_, _, None) => Err(Reason::NoTicket),' '        (_, _, None) => Err(Reason::Malformed),' no_ticket_runs_yellow_in_log_mode_and_is_refused_in_enforce
# LG9 a host with no name file takes any ticket for hosta
lg '        (None, _, Some(_)) => Err(Reason::HostUnset),' '        (None, _, Some(w)) => login_ticket::check(Some(w), keys.as_ref().map_err(|e| *e), "hosta", hostkey.as_deref().unwrap_or(""), now),' \
   a_host_file_that_is_missing_is_the_gates_fault
# LG10 a login without a command gets a shell
lg '        (_, None) => (None, Some("no-command")),' '        (_, None) => (Some(Exec::Bash(String::new())), None),' no_command_is_refused_in_both_modes_even_with_a_good_ticket
# LG11 enforce mode runs a refused login
lg '        (false, Some(_)) => (None, None),' '        (false, Some(p)) => (Some(p), None),' no_ticket_runs_yellow_in_log_mode_and_is_refused_in_enforce
# LG12 a log that cannot be written is not reported
lg 'let log_failed = append_log(&place.log, &line).is_err();' 'let log_failed = append_log(&place.log, &line).is_err() && false;' \
   a_log_that_cannot_be_written_changes_no_verdict_and_says_so
# LG13 the tailnet range is wrong
lg '(v.octets()[1] & 0xc0) == 64 =>' '(v.octets()[1] & 0xc0) == 0 =>' source_is_a_class_never_an_address
# LG14 a long key-like run is logged whole
lg '        if j - i >= 20 {' '        if j - i >= 200 {' the_command_in_the_log_is_cut_and_masked
# LG15 the command is logged past 60 characters
lg '    out.chars().take(60).collect()' '    out.chars().take(600).collect()' the_command_in_the_log_is_cut_and_masked
# LG16 the self-test passes without keys
lg '    ok &= keys.is_ok();' '    ok &= keys.is_ok() || true;' self_test_fails_on_a_missing_key_or_host_and_an_odd_mode_word
# LG17 the self-test passes without a host name or with an odd mode word
lg '    ok &= host.is_some();' '    ok &= host.is_some() || true;' self_test_fails_on_a_missing_key_or_host_and_an_odd_mode_word
lg $'            ok = false;\n            "UNREADABLE WORD' $'            ok &= true;\n            "UNREADABLE WORD' self_test_fails_on_a_missing_key_or_host_and_an_odd_mode_word
# LG18 the command is cut before it is masked: a key that starts near the cut is printed up to the cut (f163c L1)
lg '        .take(MASK_SCAN)' '        .take(MASK_SCAN.min(60))' the_command_in_the_log_is_cut_and_masked
# LG19 a login refused for having no command uses up a connection (f163c L3)
lg '        Ok(t) if plan.is_none() => {' '        Ok(t) if plan.is_none() && false => {' no_command_is_refused_in_both_modes_even_with_a_good_ticket
# LG20 the self-test passes without bash or the sftp server (f163c L2)
lg '        ok &= runs;' '        ok &= runs || true;' self_test_fails_on_a_missing_key_or_host_and_an_odd_mode_word
# LT22–LT26, LG21–LG22: ticket v2, the host key (08de5 12-06, PLAN-ticket-cap-line r1 / f163c M1; slice 3 c8)
# LT22 a host key value that is not 64 lower hex is taken
lt '        || !lower_hex(v[5], 64)' '        || (false && !lower_hex(v[5], 64))' malformed_texts_are_refused_before_any_signature
# LT23 a ticket for another host key passes on the host it names
lt '    if t.hostkey != hostkey {' '    if false && t.hostkey != hostkey {' another_host_key_refuses_on_the_named_host
# LT24 a blob of another key kind is hashed as if it were ed25519
lt '    (blob.len() == 51 && blob.starts_with(' '    (blob.len() == 51 || blob.starts_with(' hostkey_values_come_only_from_one_ed25519_key
# LT25 a .pub line of another kind word is read
lt '    if w.next()? != "ssh-ed25519" {' '    if w.next()?.is_empty() {' hostkey_values_come_only_from_one_ed25519_key
# LG21 a missing host key file is not the gate's fault (it would read as no ticket)
lg '        (_, None, Some(_)) => Err(Reason::HostkeyUnset),' '        (_, None, Some(_)) => Err(Reason::NoTicket),' a_ticket_for_another_host_key_and_a_missing_key_file
# LG22 the self-test passes without the host key file
lg '    ok &= hostkey.is_some();' '    ok &= hostkey.is_some() || true;' self_test_fails_on_a_missing_key_or_host_and_an_odd_mode_word
