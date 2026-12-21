#!/usr/bin/env bash
# aib-knives: os=macos   # consent_run is macOS only (the approval agent is a LaunchAgent)
# aib-knives: timeout=60m
# FD1–FD38, FD8 / FD18 / FD22 / FD26 / FD34–FD36 retired (6770f 12-04 PLAN-consent-frontdoor r9 first part; 3e53b r0 M1 / r8, f163c r0 L1 / N;
# r2: f163c 15:10 + REVIEW-frontdoor1 M1 / M3 / L1 / N1 / N2, 3e53b N1):
# aibd itself is the approval agent: the window comes from the sheet's bytes only, the bytes shown
# are the bytes run, only SIGN sheets, nothing runs without the owner key; the agent becomes aibd
# itself only with the owner key. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
fr() { python3 -I scripts/knife.py crates/aibd/src/consent_run.rs "$1" "$2" \
  --expect-fail "consent_run::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::$3"; }
# r44 (001c4 12-17): no_sha / kept moved to sha_hide.rs unchanged; their knives (FD27–FD31) mutate it there
# and run the same consent_run tests. Its own name: a second fs() below had taken it over
fh() { python3 -I scripts/knife.py crates/aibd/src/sha_hide.rs "$1" "$2" \
  --expect-fail "consent_run::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::$3"; }
ft() { python3 -I scripts/knife.py crates/aibd/src/touch.rs "$1" "$2" \
  --expect-fail "consent_run::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::$3"; }
fp() { python3 -I scripts/knife.py crates/aib-consent/src/prepare.rs "$1" "$2" \
  --expect-fail "consent_run::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::$3"; }
fs() { python3 -I scripts/knife.py crates/aib-sys/src/presence_macos.rs "$1" "$2" \
  --expect-fail "consent_run::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::$3"; }
fa() { python3 -I scripts/knife.py crates/aibd/src/consent_agent.rs "$1" "$2" \
  --expect-fail "consent_agent::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_agent::tests::$3"; }
# FD1 the window sha is not the bytes' sha
fr '        &sha[..WINDOW_SHA],' \
   '        &sha_hex(name.as_bytes())[..WINDOW_SHA.min(sha.len())],' \
   the_window_is_made_from_the_bytes_only
# FD2 the request's summary reaches the window
fr '            Ok(w) => w,' \
   '            Ok(w) => format!("{w}{}", req.get("summary").and_then(Value::as_str).unwrap_or("")),' \
   nothing_from_the_request_reaches_the_window
# FD3 a request of another kind is asked and run
fr '        if ready.kind != Kind::SignScript {' \
   '        if false && ready.kind != Kind::SignScript {' \
   only_sign_sheets_are_taken
# FD4 the run reads the sheet again from its path (3e53b r0 M1)
fr '        let job = self.job(q, rid, &log, env, run.bytes);' \
   '        let job = self.job(q, rid, &log, env, std::fs::read(self.home.join(".ez2-aib/pending/SIGN-t-6770f-1204.sh")).unwrap_or(run.bytes));' \
   what_runs_is_the_bytes_shown_even_when_the_file_changes_after
# FD5 the owner key does not sign the sha
fr '    format!("aibd-consent-run\n{sha}\n{rid}\n").into_bytes()' \
   '    { let _ = sha; format!("aibd-consent-run\n{rid}\n").into_bytes() }' \
   nothing_from_the_request_reaches_the_window
# FD6 hosts taken out of commands, not HOST= lines (f163c N)
fr '        if let Some(h) = l.strip_prefix("HOST=") {' \
   '        if let Some(h) = l.split_once("ssh root@").map(|x| x.1).or_else(|| l.strip_prefix("HOST=")) {' \
   hosts_come_from_host_lines_not_from_commands
# FD7 no owner key and the sheet still runs
fr '        Err(self.0)' \
   '        { let _ = self.0; Ok(Vec::new()) }' \
   no_owner_key_runs_nothing
# FD9 with the owner key the agent keeps the tree's aib
fa '        (Form::OneX { .. } | Form::Aibd { .. } | Form::Aibd2 { .. }, true) => Some(aibd.to_owned()),' \
   '        (Form::OneX { .. } | Form::Aibd { .. } | Form::Aibd2 { .. }, true) => None,' \
   with_the_owner_key_a_1x_or_r6_agent_becomes_aibd_itself
# FD10 without the owner key the agent becomes aibd itself (3e53b r8 3)
fa '        (Form::OneX { aib }, false) => Some(aib.clone()),' \
   '        (Form::OneX { aib }, false) => { let _ = aib; Some(aibd.to_owned()) }' \
   without_the_owner_key_the_agent_keeps_the_trees_aib
# FD11 two different aibd paths read as aibd itself
fa '                if aibd == again && aibd.starts_with('\''/'\'') && aibd.ends_with("/aibd") =>' \
   '                if (true || aibd == again) && aibd.starts_with('\''/'\'') && aibd.ends_with("/aibd") =>' \
   aibd_twice_reads_as_aibd2_and_another_second_program_is_not_ours
# FD12 the Secure Enclave reuses a fingerprint for the next signature (f163c 15:10: two sheets ⇒ two fingers)
fs $'    unsafe { ctx.setTouchIDAuthenticationAllowableReuseDuration(0.0) };\n    let key = restore(' \
   $'    unsafe { ctx.setTouchIDAuthenticationAllowableReuseDuration(300.0) };\n    let key = restore(' \
   a_fingerprint_is_never_reused_for_another_signature
# FD13 the same, in the window that can be closed
fs $'    unsafe { ctx.setTouchIDAuthenticationAllowableReuseDuration(0.0) };\n    let fired = ' \
   $'    unsafe { ctx.setTouchIDAuthenticationAllowableReuseDuration(300.0) };\n    let fired = ' \
   a_fingerprint_is_never_reused_for_another_signature
# FD14 run-once mends the key folders as the server start does (f163c REVIEW-frontdoor1 M1)
ft $'    let key = load(&key_dir(data))?;\n    let read_only = KeyPresence::new(dev, key)?;' \
   $'    crate::owner_method::mend_dirs(data);\n    let key = load(&key_dir(data))?;\n    let read_only = KeyPresence::new(dev, key)?;' \
   the_read_only_key_leaves_a_change_of_method_alone
# FD15 the window names the link, not the sheet read (L1)
fp '    let name = path.file_name().map(PathBuf::from).ok_or_else(changed)?;' \
   '    let name = Path::new(&argv[1]).file_name().map(PathBuf::from).ok_or_else(changed)?;' \
   a_link_shows_the_name_of_the_sheet_it_points_to
# FD16 the owner's signature is not kept (N2)
fr $'                        d.push((\n                            "owner_sig".into(),' \
   $'                        let _ = &sig;\n                        d.push((\n                            "owner_sig_dropped".into(),' \
   what_runs_is_the_bytes_shown_even_when_the_file_changes_after
# FD17 a refused kind says nothing a seat can read (f163c 15:10)
fr '            d.push(("say".into(), Value::from(SIGN_ONLY_SAY)));' \
   '            d.push(("say".into(), Value::from("")));' \
   only_sign_sheets_are_taken
# FD19 a request with no id is asked and run (3e53b N1)
fr '        if !request::id_ok(&rid) {' \
   '        if false && !request::id_ok(&rid) {' \
   an_empty_request_id_is_refused
# FD20 the supervisor asks by itself when a run is quiet (f163c M3)
fr '            quiet: supervise::HARD_DEFAULT,' \
   '            quiet: supervise::quiet_period(None),' \
   the_supervisor_opens_no_window_by_itself
# FD21 the supervisor asks by itself when a run is long (f163c M3)
fr '            ask_after: supervise::HARD_DEFAULT,' \
   '            ask_after: supervise::ASK_AFTER_DEFAULT,' \
   the_supervisor_opens_no_window_by_itself
# FD23 ask-stop says "stop" (ebab8 15:37: no window, the run goes on)
fr 'const KEEP_RUNNING: u8 = 1;' \
   'const KEEP_RUNNING: u8 = 0;' \
   ask_stop_never_opens_a_window
# FD24 with a change under way, run-once mends the folders and takes the new key away (3e53b r2 L1)
ft $'    let key = load(&key_dir(data))?;\n    let read_only = KeyPresence::new(dev, key)?;' \
   $'    crate::owner_method::mend_dirs(data);\n    let key = load(&key_dir(data))?;\n    let read_only = KeyPresence::new(dev, key)?;' \
   during_a_change_of_method_the_key_in_use_signs
# FD25 the sheet's purpose reaches the window as written (c2f0b L1: a second sha)
fr '    let purpose = whole(&purpose(bytes), PURPOSE_MAX).ok_or(TooLong {' \
   '    let purpose = Some(purpose(bytes)).ok_or(TooLong {' \
   the_sheets_own_words_cannot_show_a_second_sha
# FD27 runs of hex digits are kept (c2f0b L1)
fh '        let enough = if pieces.len() > 1 { 12 } else { 8 };' \
   '        let enough = if pieces.len() > 1 { 120 } else { 80 };' \
   the_sheets_own_words_cannot_show_a_second_sha
# FD28 a separator between hex digits ends the run (f163c r6 / r7 L1)
fh '            if gap > 0 && c.get(i + gap).is_some_and(char::is_ascii_hexdigit) {' \
   '            if gap == 1 && c.get(i + gap).is_some_and(char::is_ascii_hexdigit) {' \
   the_sheets_own_words_cannot_show_a_second_sha
# FD29 full-width letters and digits pass as they are (f163c r6 L1)
fh "            '\\u{FF01}'..='\\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c)," \
   "            '\\u{FF01}'..='\\u{FF5E}' => c," \
   the_sheets_own_words_cannot_show_a_second_sha
# FD30 a look-alike letter passes as it is (c2f0b r6 L1)
fh '        .map(|c| if kept(c) { c } else { '"'"'?'"'"' })' \
   '        .map(|c| if kept(c) || c != '"'"'?'"'"' { c } else { '"'"'?'"'"' })' \
   the_sheets_own_words_cannot_show_a_second_sha
# FD31 any run of digits and dots passes as an IPv4 address (3e53b r8 N1)
fh '            !letter && dots_only && pieces.len() == 4 && pieces.iter().all(|n| (1..=3).contains(n));' \
   '            !letter && dots_only && !pieces.is_empty() && pieces.iter().all(|n| (1..=4).contains(n));' \
   the_sheets_own_words_cannot_show_a_second_sha
# FD32 the SIGN file name reaches the window at any length (Andy 12-04 16:05 via ebab8; 001c4 12-16 丙:
# no longer cut, refused when over NAME_MAX)
fr '    let name = whole(name, NAME_MAX).ok_or(TooLong {' \
   '    let name = whole(name, usize::MAX).ok_or(TooLong {' \
   a_field_at_its_most_is_shown_whole_and_one_over_is_refused
# FD33 the HOST= line reaches the window at any length (001c4 12-16 丙: refused when over)
fr '    let hosts = whole(&hosts, HOSTS_LINE_MAX).ok_or(TooLong {' \
   '    let hosts = whole(&hosts, usize::MAX).ok_or(TooLong {' \
   a_field_at_its_most_is_shown_whole_and_one_over_is_refused
# FD34 / FD35 / FD36 retired (001c4 12-16 丙): nothing is cut any more, so there is no cut to look at
# again for a sha and no mode word to lose from the middle of a name; a name over NAME_MAX is refused
# whole (CWN knives in knives-consent-window-001c4.sh)
# FD37 the name is counted before the sha is taken out (ebab8 23:44: FD26 retired, the one layer left
# has a knife; 001c4 12-16 丙: the count, where the cut was)
fr '    let count = shown.chars().count();' \
   '    let count = s.chars().count().max(shown.chars().count());' \
   the_sheets_own_words_cannot_show_a_second_sha
# FD38 whole() (once short()) does not take the sha out again (no_sha twice is not once: a sha word
# between two short runs; ebab8 12-05 00:1x, 3e53b's way)
fr '    let shown = no_sha(&no_sha(s));' \
   '    let shown = no_sha(s);' \
   no_sha_twice_is_not_always_once
