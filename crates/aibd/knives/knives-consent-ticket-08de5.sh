#!/usr/bin/env bash
# aib-knives: os=macos   # consent_run / consent_ticket are macOS only (the approval agent is a LaunchAgent)
# CT1–CT15, CT33–CT45 (08de5 12-06, PLAN-login-ticket-issue-aibd-08de5-1205 r1 §3 + r2, PLAN-ticket-cap-line; slice 3 commits 3–5′): every rule of the
# root login run ticket consent issues is bitten by its own test. Each knife must turn its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kt() { python3 -I scripts/knife.py crates/aibd/src/consent_ticket.rs "$1" "$2" \
  --expect-fail "consent_ticket::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_ticket::tests::$3"; }
kr() { python3 -I scripts/knife.py crates/aibd/src/consent_run.rs "$1" "$2" \
  --expect-fail "consent_run::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::$3"; }
# CT1 a sheet that names no gate host gets a ticket (gate hosts: this Mac's hosts.json, ebab8 22:36 A)
kt '        if let Some(w) = book.word_of(h) {' \
   '        if let Some(w) = book.word_of(h).or(Some("gatea")) {' \
   a_sheet_without_a_gate_host_gets_no_ticket
# CT2 a name that only starts like a gate host's (the rescue entry, a longer name) gets one
python3 -I scripts/knife.py crates/aib-signlint/src/gates.rs '            .find(|g| g.names.contains(&n))' \
  '            .find(|g| g.names.iter().any(|x| n.starts_with(x.as_str())))' \
  --expect-fail "consent_ticket::tests::the_rescue_entry_gets_no_ticket" \
  -- cargo test -p aibd --locked --lib "consent_ticket::tests::the_rescue_entry_gets_no_ticket"
# CT3 the sheet's life is not held between the floor and the gate's ceiling
kt '        n.clamp(TTL_FLOOR, aib_login_ticket::TTL_MAX)' '        n' ttl_from_header_clamped
# CT4 the ticket loses the sheet sha256 and the request id (D3: what the finger binds)
kt '            sheet_sha,' '            &{ let _ = sheet_sha; "0".repeat(64) },' the_ticket_carries_sheet_sha_and_rid
kt '            rid,' '            { let _ = rid; "x" },' the_ticket_carries_sheet_sha_and_rid
# CT5 the ML-DSA half is signed the deterministic way (c2f0b 07:40: always hedged)
kt '        if !(self.rnd)(&mut rnd[..]) {' '        if !{ rnd.fill(0); true } {' consent_ticket_mldsa_is_hedged
# CT6 a ticket is handed out without the gate's own check
kt '        .map_err(|r| match r {' \
   '        .or_else(|_| aib_login_ticket::parse_text(plan.text.as_bytes())).map_err(|r| match r {' \
   the_ticket_verifies_with_the_gate_parser
# CT7 the done record keeps the signature itself (c2f0b L2 r1)
kt '            ("p256_sig_sha256".to_owned(), Value::from(sha256_hex(der))),' \
   '            ("p256_sig_sha256".to_owned(), Value::from(hex(der))),' \
   done_record_has_no_signature_bytes
# CT8 the window does not say a ticket goes out (f163c N2; the change is in consent_ticket.rs, the test in consent_run)
python3 -I scripts/knife.py crates/aibd/src/consent_ticket.rs \
  '        Some((head, last)) => format!("{head}\n{}\n{last}", window_line(p)),' \
  '        Some((head, last)) => format!("{head}\n{last}"),' \
  --expect-fail "consent_run::tests::the_window_says_a_ticket_goes_out" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::the_window_says_a_ticket_goes_out"
# CT9 the finger signs the binding, not the ticket text
kr '            .map_or_else(|| binding(&sha, &rid), |p| p.text.clone().into_bytes());' \
   '            .map_or_else(|| binding(&sha, &rid), |_p| binding(&sha, &rid));' \
   one_touch_signs_the_ticket_text
# CT10 the wire goes into the sheet's environment (PLAN-ticket-cap-line 乙′: it never does)
kr '        env.extend(self.locale.iter().cloned());' \
   $'        env.extend(self.locale.iter().cloned());\n        env.extend(run.ticket.clone().map(|t| (crate::consent_ticket::TICKET_ENV.to_owned(), t)));' \
   the_sheet_env_has_no_ticket
# CT11 a sheet parameter may carry the ticket's name (E2)
python3 -I scripts/knife.py crates/aib-consent/src/params.rs '    "EZ2_RUN_TICKET",' '    "EZ2_RUN_TICKET_X",' \
  --expect-fail "params::tests::a_sheet_param_named_ez2_run_ticket_is_refused" \
  -- cargo test -p aib-consent --locked --lib "params::tests::a_sheet_param_named_ez2_run_ticket_is_refused"
# CT12 (r2, f163c L2) the host takes a ticket whose ML-DSA part alone was changed
python3 -I scripts/knife.py crates/aib-login-ticket/src/lib.rs '    if !keys.mldsa.verify(&text, CTX, &ml) {' \
  '    if false && !keys.mldsa.verify(&text, CTX, &ml) {' \
  --expect-fail "login_gate::tests::login_gate_refuses_a_ticket_with_only_the_mldsa_part_changed" \
  -- cargo test -p aib-cloud-host --locked --bin ez2-login-gate "login_gate::tests::login_gate_refuses_a_ticket_with_only_the_mldsa_part_changed"
# CT13 the ticket is kept in the record with the owner's signature as well
kr $'                    Some(p) => self.issue(p, &sig, &mut d),' \
   $'                    Some(p) => {\n                        d.push(("owner_sig".into(), Value::from(crate::owner_method::hex(&sig))));\n                        self.issue(p, &sig, &mut d)\n                    }' \
   done_record_has_ticket_and_sig_kind
# CT14 the sheet's bash found on PATH (RULING-ticket-env 6)
kr '            argv: vec!["/bin/bash".into(), supervise::SCRIPT_ARG.into()],' \
   '            argv: vec!["bash".into(), supervise::SCRIPT_ARG.into()],' \
   the_sheet_runs_with_the_system_bash
# CT15 a gate host sheet without `# login-max:` gets a default (RULING-ticket-env 4)
kt '        let max = login_max(bytes).ok_or("no_login_max")?;' \
   '        let max = login_max(bytes).unwrap_or(4);' \
   login_max_is_what_the_sheet_says
# CT33–CT40 the supervisor's line server (PLAN-ticket-cap-line 乙′ r1, c6)
kc() { python3 -I scripts/knife.py crates/aibd/src/consent_cap.rs "$1" "$2" \
  --expect-fail "consent_cap::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_cap::tests::$3"; }
# CT33 a sender that is not this aibd's file passes (c2f0b L1)
kc '        if self.me.is_none() || file_id(&exe) != self.me {' '        if false && (self.me.is_none() || file_id(&exe) != self.me) {' a_replaced_binary_at_the_same_path_is_refused
# CT34 a sender outside the sheet's tree passes
kc '            if p == job_pid {' '            if p == job_pid || p != 0 {' each_refusal_has_its_reason
# CT35 a host not on the ticket passes
kc '        if !self.hosts.contains(&host) {' '        if false && !self.hosts.contains(&host) {' each_refusal_has_its_reason
# CT36 one more than max passes
kc '            if *used >= self.max {' '            if *used > self.max {' the_max_plus_first_request_is_refused
# CT37 a command that is no consent ssh line of the sheet passes (f163c L1, c2f0b / f163c L1 on b9e6132315)
kc '        if mine.is_empty() {' '        if false && mine.is_empty() {' each_refusal_has_its_reason
# CT38 stdin other than the declared line's heredoc (or not empty when it has none) passes
kc '        if !fed {' '        if false && !fed {' each_refusal_has_its_reason
# CT39 ssh reads the user's config files (ruling 8)
kc '        let mut args: Vec<String> = vec!["-F".into(), "/dev/null".into()];' '        let mut args: Vec<String> = vec![];' the_ticket_reaches_only_the_spawned_ssh
# CT40 the Mac checks another kind of host key than the gate hashes (N1 r1)
kc '            ("HostKeyAlgorithms", "ssh-ed25519"),' '            ("HostKeyAlgorithms", "ssh-ed25519,rsa-sha2-512"),' the_ticket_reaches_only_the_spawned_ssh
# CT41 a refusal leaves the line open (PLAN-ticket-cap-line §1.5.5)
python3 -I scripts/knife.py crates/aib-consent/src/cap.rs '        if matches!(answer, Answer::Refused(_)) {' '        if false && matches!(answer, Answer::Refused(_)) {' \
  --expect-fail "a_request_is_answered_and_its_sender_known" \
  -- cargo test -p aib-consent --locked --test cap a_request_is_answered_and_its_sender_known
# CT42 a consent ssh line inside a heredoc body counts as a declaration (f163c N1 on c95943d0ee)
python3 -I scripts/knife.py crates/aibd/src/consent_cap.rs '                body_until = Some((d, dash));' '                let _ = (d, dash);' \
  --expect-fail "consent_cap::decl_tests::requests_are_the_sheets_consent_ssh_lines" \
  -- cargo test -p aibd --locked --lib "consent_cap::decl_tests::requests_are_the_sheets_consent_ssh_lines"
# CT43–CT45 signlint T1 on a sheet that uses the capability line (c9)
t9() { python3 -I scripts/knife.py crates/aib-signlint/src/ticket.rs "$1" "$2" \
  --expect-fail "t1_a_line_sheet_reaches_a_gate_host_only_through_consent" \
  -- cargo test -p aib-signlint --locked --test signlint t1_a_line_sheet_reaches_a_gate_host_only_through_consent; }
# CT43 the ticket / fd names pass
t9 '        if NAMES.iter().any(|w| l.contains(w)) {' '        if false && NAMES.iter().any(|w| l.contains(w)) {'
# CT44 <<- passes
t9 '        if l.contains("<<-") {' '        if false && l.contains("<<-") {'
# CT45 a plain ssh to a gate host passes
t9 '            } else if !consent && to_gate {' '            } else if false && !consent && to_gate {'
# CT45b with no gate host list read, a plain ssh passes (it must be refused: fail-closed)
t9 '            if !consent && book.is_empty() {' '            if false && !consent && book.is_empty() {'
# CT46–CT51 ticket v2: the host key the sheet pins (08de5 12-06, PLAN-ticket-cap-line r1 / f163c M1; slice 3 c8)
# CT46 the ticket's host key is not the sheet's
kt '        let hostkey = aib_login_ticket::hostkey_of_b64(&ssh.host_key).ok_or("gate_ssh_hostkey")?;' \
   '        let hostkey = { let _ = &ssh.host_key; "0".repeat(64) };' \
   the_ticket_carries_sheet_sha_and_rid
# CT47 a gate host sheet without the `# gate-ssh:` line still gets a ticket
kt '        let ssh = crate::consent_cap::ssh_line(bytes)?;' \
   '        let ssh = crate::consent_cap::ssh_line(bytes).unwrap_or(crate::consent_cap::SshLine { host_name: String::new(), user: String::new(), port: 22, identity_file: String::new(), host_key: "AAAAC3NzaC1lZDI1NTE5AAAAIBERERERERERERERERERERERERERERERERERERERERER".to_owned() });' \
   the_ticket_carries_sheet_sha_and_rid
# CT48 the window names another key than the ticket (the change is in consent_ticket.rs, the test in consent_run)
python3 -I scripts/knife.py crates/aibd/src/consent_ticket.rs '        &p.hostkey[..16]' '        &p.hostkey[16..32]' \
  --expect-fail "consent_run::tests::the_window_says_a_ticket_goes_out" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::the_window_says_a_ticket_goes_out"
# CT49 the done record does not say where the ssh went
kt '            ("host_name".to_owned(), Value::from(plan.host_name.clone())),' '' done_record_has_no_signature_bytes
# CT50 the supervisor starts ssh for a key the ticket does not name
kc '        if aib_login_ticket::hostkey_of_b64(&s.host_key).as_deref() != Some(self.hostkey.as_str()) {' \
   '        if false && aib_login_ticket::hostkey_of_b64(&s.host_key).as_deref() != Some(self.hostkey.as_str()) {' \
   a_sheet_pinning_another_host_key_than_the_ticket_starts_no_ssh
# CT51 a done entry does not say which host key it was held to
kc '                entry["hostkey16"] = json!(self.hostkey.get(..16).unwrap_or_default());' \
   '                entry["hostkey16"] = json!("");' \
   the_ticket_reaches_only_the_spawned_ssh
# CT52–CT54 PLAN-ticket-cap-line §4 tests that were missing (f163c 21:21 on 30c0048082; slice 3 c10)
# CT52 the wire goes into the sheet's environment: the client the sheet starts (non-platform, like "$AIBD") shows it to ps -E
kr '        env.extend(self.locale.iter().cloned());' \
   $'        env.extend(self.locale.iter().cloned());\n        env.extend(run.ticket.clone().map(|t| (crate::consent_ticket::TICKET_ENV.to_owned(), t)));' \
   ps_eww_reads_no_ticket_from_the_sheet_or_the_client
# CT53 a refused request is not in the done record
kc '        if let Ok(mut l) = self.log.lock() {' '        if let (Answer::Exit(_), Ok(mut l)) = (&answer, self.log.lock()) {' \
   each_refusal_has_its_reason
# CT54 the line stays open after the sheet's main process ended (a descendant left behind can still ask)
python3 -I scripts/knife.py crates/aib-consent/src/supervise.rs '        let _ = ctl.shutdown(std::net::Shutdown::Both);' '        let _ = &ctl;' \
  --expect-fail "the_line_closes_when_the_sheet_ends" \
  -- cargo test -p aib-consent --locked --test cap the_line_closes_when_the_sheet_ends
# CT55 no Homebrew bash on the machine and the ps -E control is skipped instead of red (f163c 21:42)
kr "'/opt/homebrew/bin/bash' -c" "'/opt/homebrew/bin/no-such-bash' -c" ps_eww_reads_no_ticket_from_the_sheet_or_the_client
# CT56–CT57 the gate host book (aib-signlint gates.rs; ebab8 22:36 A): anything malformed trusts nothing
gb() { python3 -I scripts/knife.py crates/aib-signlint/src/gates.rs "$1" "$2" \
  --expect-fail "gates::tests::anything_malformed_is_no_gate_host_at_all" \
  -- cargo test -p aib-signlint --locked --lib "gates::tests::anything_malformed_is_no_gate_host_at_all"; }
# CT56 a bad or repeated gate word is taken
gb '            if !word_ok(word) || gates.iter().any(|g| g.word == word) {' '            if false && (!word_ok(word) || gates.iter().any(|g| g.word == word)) {'
# CT57 one name standing for two gate hosts is taken
gb '            .all(|n| seen.insert(n.clone()))' '            .all(|n| { let _ = seen.insert(n.clone()); true })'
