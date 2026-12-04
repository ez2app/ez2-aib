#!/usr/bin/env bash
# aib-knives: os=macos   # consent_run is macOS only (the approval agent is a LaunchAgent)
# FD1–FD10 (6770f 12-04 PLAN-consent-frontdoor r9 first part; 3e53b r0 M1 / r8, f163c r0 L1 / N):
# aibd itself is the approval agent: the window comes from the sheet's bytes only, the bytes shown
# are the bytes run, only SIGN sheets, nothing runs without the owner key; the agent becomes aibd
# itself only with the owner key. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
fr() { python3 -I scripts/knife.py crates/aibd/src/consent_run.rs "$1" "$2" \
  --expect-fail "consent_run::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::$3"; }
fa() { python3 -I scripts/knife.py crates/aibd/src/consent_agent.rs "$1" "$2" \
  --expect-fail "consent_agent::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_agent::tests::$3"; }
# FD1 the window sha is not the bytes' sha
fr '        &sha[..WINDOW_SHA],' \
   '        &sha_hex(name.as_bytes())[..WINDOW_SHA],' \
   the_window_is_made_from_the_bytes_only
# FD2 the request's summary reaches the window
fr '        match self.ask.ask(&window(&name, &bytes), &binding(&sha, &rid)) {' \
   '        match self.ask.ask(&format!("{}{}", window(&name, &bytes), req.get("summary").and_then(Value::as_str).unwrap_or("")), &binding(&sha, &rid)) {' \
   nothing_from_the_request_reaches_the_window
# FD3 a request of another kind is asked and run
fr '        if ready.kind != Kind::SignScript {' \
   '        if false && ready.kind != Kind::SignScript {' \
   only_sign_sheets_are_taken
# FD4 the run reads the sheet again from its path (3e53b r0 M1)
fr '            script: Some(run.bytes),' \
   '            script: Some(std::fs::read(self.home.join(".ez2-aib/pending/SIGN-t-6770f-1204.sh")).unwrap_or(run.bytes)),' \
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
   '        { let _ = self.0; Ok(()) }' \
   no_owner_key_runs_nothing
# FD8 a cancelled stop question stops the run
fr $'    match ask.ask(&reason, format!("aibd-consent-stop\\n{id}\\n").as_bytes()) {\n        Ok(()) => 0,\n        Err(_) => 1,' \
   $'    match ask.ask(&reason, format!("aibd-consent-stop\\n{id}\\n").as_bytes()) {\n        Ok(()) => 0,\n        Err(_) => 0,' \
   ask_stop_is_a_stop_only_on_the_finger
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
