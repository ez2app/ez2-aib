#!/usr/bin/env bash
# aib-knives: os=unix   # tests/keyguard.rs runs the real ssh -G / ssh-keygen in a fake home (unix only)
# keyguard (r45, 001c4 12-18; DESIGN-r45-keyguard-001c4-1217 §5, afb95 REVIEW-r45-keyguard-r0 K1-K18): a
# seat's ssh / scp / sftp / rsync that would use Andy's own key is refused. Each knife breaks one
# judgement and must turn its own test red; K4 / K5 / K15 break the let-through direction.
# Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ku() { python3 -I scripts/knife.py crates/aib-seathook/src/keyguard.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-seathook --locked --lib "keyguard::tests::$3"; }
ks() { python3 -I scripts/knife.py crates/aib-seathook/src/sheetguard.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-seathook --locked --lib "keyguard::tests::$3"; }
ki() { python3 -I scripts/knife.py crates/aib-seathook/src/keyguard.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-seathook --locked --test keyguard "$3"; }
# KG0 control: a comment changes, the 17 unit tests and the 5 real-program tests stay green
cargo run -q --locked -p aib-xtask -- knife-control --name KG0 \
  --mark crates/aib-seathook/src/keyguard.rs '/// What to do with one call.' \
  --run 'test keyguard::tests::=17' \
  -- cargo test -p aib-seathook --locked --lib keyguard::tests:: \
  --then --run 'test =5' \
  -- cargo test -p aib-seathook --locked --test keyguard
# K1/K2 Andy's key by fingerprint is not seen
ku '            Ok(Some(fp)) if cfg.andy_keys.contains(&fp) => {' \
        '            Ok(Some(fp)) if cfg.andy_keys.contains(&fp) && fp.is_empty() => { // knife' \
  andys_key_to_a_test_machine_is_refused
# K3 a place not on the table is let through
ku '    if !cfg.test_hosts.contains(&r.hostname) {' \
        '    if !cfg.test_hosts.contains(&r.hostname) && r.hostname.is_empty() { // knife' \
  andys_key_to_a_test_machine_is_refused
# K13 identitiesonly no (the agent / default keys may hand over Andy's key) is let through
ku '    if !r.identitiesonly {' \
        '    if !r.identitiesonly && r.hostname.is_empty() { // knife' \
  andys_key_to_a_test_machine_is_refused
# K11 a jump host is let through
ku '    if r.proxyjump != "none" && !r.proxyjump.is_empty()' \
        '    if r.proxyjump != "none" && r.proxyjump.is_empty() // knife' \
  andys_key_to_a_test_machine_is_refused
# K6 ssh -G failing or taking 5 s is let through
ku '        Err(e) => return (Verdict::Block(format!("ssh -G {}: {e}", t.dest)), None),' \
        '        Err(e) => return (if e.is_empty() { Verdict::Block(t.dest.clone()) } else { Verdict::Pass }, None), // knife' \
  andys_key_to_a_test_machine_is_refused
# K14 a key whose fingerprint cannot be read is let through
ku '            Err(e) => return Verdict::Block(format!("{f}: fingerprint not read: {e}")),' \
        '            Err(_e) => {} // knife' \
  a_key_whose_fingerprint_cannot_be_read_is_refused
# M2 scp -S (another program to connect with) is read as nothing
ku "                } else if c == 'S' && port_flag.is_some() {" \
        "                } else if c == 'S' && port_flag.is_none() { // knife" \
  andys_key_to_a_test_machine_is_refused
# M2 an rsync daemon (host::module) is read as a plain place
ku '                if o.starts_with("rsync://") || o.contains("::") {' \
        '                if o.starts_with("rsync://") { // knife' \
  andys_key_to_a_test_machine_is_refused
# K12 GIT_SSH_COMMAND by a path is not seen
ku '|| k.eq_ignore_ascii_case("GIT_SSH_COMMAND")' \
        '|| k.eq_ignore_ascii_case("GIT_SSH_COMMANDX")' \
  layer_a_reads_the_programs_and_leaves_the_rest
# K17 ssh by a path whose words cannot be read is left to layer B (which never sees it)
ku '            Err(e) if absolute => {' \
        '            Err(e) if absolute && e.is_empty() => { // knife' \
  layer_a_on_whole_commands
# layer A does not look inside bash -c
ks '                if let Some(at) = args.iter().position(|a| a == "-c") {' \
        '                if let Some(at) = args.iter().position(|a| a == "-C") { // knife' \
  layer_a_on_whole_commands
# K16 a stand-in that reaches itself again and again is not stopped
ku '    if depth >= 2 {' \
        '    if depth >= 3 { // knife' \
  layer_b_judges_the_real_argv
# K16 the real program found is this very file under another name
ku '        if !cand.is_file() || same(&cand, me) {' \
        '        if !cand.is_file() || (same(&cand, me) && cand.as_os_str().is_empty()) { // knife' \
  the_real_program_is_not_the_stand_in
# K10 settings with no key of Andy's are taken as read
ku '    if c.andy_keys.is_empty() {' \
        '    if c.andy_keys.is_empty() && c.test_hosts.len() > 99 { // knife' \
  settings_not_read_are_said
# L3 a header's value is logged
ku '            hide_header = true;' \
        '            hide_header = out.is_empty(); // knife' \
  events_are_masked
# K4 (let through) a seat key to a test machine is refused
ku '    let mut worst = Verdict::Pass;' \
        '    let mut worst = Verdict::LogOnly; // knife' \
  a_seat_key_passes_and_github_is_logged_only
# K5 (let through) github.com is not logged only but refused
ku '    if cfg.log_only.contains(&r.hostname) {' \
        '    if cfg.log_only.contains(&r.hostname) && r.hostname.is_empty() { // knife' \
  a_seat_key_passes_and_github_is_logged_only
# K15 (let through) grep / man of the word ssh is taken as a call
ku '    if !matches!(b.as_str(), "ssh" | "scp" | "sftp" | "rsync" | "git") {' \
        '    if !matches!(b.as_str(), "ssh" | "scp" | "sftp" | "rsync" | "git" | "grep") { // knife' \
  layer_a_reads_the_programs_and_leaves_the_rest
# the fingerprint is not the one ssh-keygen prints (real ssh-keygen in a fake home)
ki '    Ok(format!("SHA256:{}", b64_encode_nopad(&d)))' \
        '    Ok(format!("SHA256:{}", b64_encode_nopad(&d[1..]))) // knife' \
  fingerprints_match_ssh_keygen
# L1 (afb95 12-18) a control socket: controlmaster auto let through
ku '    if !matches!(r.controlmaster.as_str(), "" | "no" | "false")' \
        '    if !matches!(r.controlmaster.as_str(), "" | "no" | "false" | "auto") // knife' \
  a_control_socket_to_a_test_machine_is_refused
# L1 a controlpath let through
ku '        || !matches!(r.controlpath.as_str(), "" | "none")' \
        '        || !matches!(r.controlpath.as_str(), "" | "none") && r.hostname.is_empty() // knife' \
  a_control_socket_to_a_test_machine_is_refused
# L1 ssh -S not given to ssh -G (the socket not seen)
ku 'const SSH_KEEP: &str = "FiJlopS";' \
        'const SSH_KEEP: &str = "FiJlop"; // knife' \
  a_control_socket_to_a_test_machine_is_refused
# L2 git config core.sshCommand by a path let through
ku '        return by_path(v).then(|| v.clone());' \
        '        return (by_path(v) && v.is_empty()).then(|| v.clone()); // knife' \
  settings_that_stay_are_refused_by_a_path_only
# L2 export GIT_SSH_COMMAND / RSYNC_RSH by a path let through
ku '.find(|(k, v)| VARS.iter().any(|n| n.eq_ignore_ascii_case(k)) && by_path(v))' \
        '.find(|(k, v)| VARS.iter().any(|n| n.eq_ignore_ascii_case(k)) && by_path(v) && k.is_empty())' \
  settings_that_stay_are_refused_by_a_path_only
# L2 let-through direction: a plain name (layer B sees it) refused
ku '.find(|(k, v)| VARS.iter().any(|n| n.eq_ignore_ascii_case(k)) && by_path(v))' \
        '.find(|(k, v)| VARS.iter().any(|n| n.eq_ignore_ascii_case(k)) && (by_path(v) || !k.is_empty()))' \
  settings_that_stay_are_refused_by_a_path_only
# M4 (afb95 12-18) a lasting setting in a command not split let through
ku '        Err(e) if names_lasting_setting(cmd) => {' \
        '        Err(e) if names_lasting_setting(cmd) && e.is_empty() => { // knife' \
  a_lasting_setting_in_what_cannot_be_split_is_refused
# M4 core.sshCommand not named
ku '    ["git_ssh", "rsync_rsh", "sshcommand"]' \
        '    ["git_ssh", "rsync_rsh"] // knife' \
  a_lasting_setting_in_what_cannot_be_split_is_refused
# M4 let-through direction: a plain ssh in what cannot be split (layer B sees it) refused
ku '        Err(_) => return None,' \
        '        Err(_) => return Some((Verdict::Block(String::new()), Vec::new())), // knife' \
  a_lasting_setting_in_what_cannot_be_split_is_refused
# L5 let-through direction: echo GIT_SSH=/x (a word, not a setting) refused
ku '        w.iter().take_while(|x| x.contains('"'"'='"'"')).collect()' \
        '        w.iter().filter(|x| x.contains('"'"'='"'"')).collect() // knife' \
  a_lasting_setting_in_what_cannot_be_split_is_refused
# L6 scp -o ControlPath not given to ssh -G
ku 'short_opts(args, vals, "FiJlo", Some('"'"'P'"'"'))?' \
        'short_opts(args, vals, "FiJl", Some('"'"'P'"'"'))? /* knife */' \
  a_control_socket_by_scp_or_rsync_is_refused
# L7 (afb95 12-18) a variable name in another case not matched (git on Windows reads git_ssh_command)
ku '.find(|(k, v)| VARS.iter().any(|n| n.eq_ignore_ascii_case(k)) && by_path(v))' \
        '.find(|(k, v)| VARS.contains(k) && by_path(v))' \
  variable_names_in_any_case_are_the_same_setting
# L7 a command naming Rsync_Rsh in another case not looked at
ku '        .any(|w| low.contains(w))' \
        '        .any(|w| cmd.contains(w) || low.is_empty())' \
  variable_names_in_any_case_are_the_same_setting
# L7 (afb95 L1 12-18) layer B reads rsync_rsh only in upper case
ku '.find(|(n, _)| n.eq_ignore_ascii_case(k))' \
        '.find(|(n, _)| n == k)' \
  layer_b_and_git_read_a_variable_name_in_any_case
# L7 (afb95 L1 12-18) git_override reads git_ssh_command only in upper case
ku 'k.eq_ignore_ascii_case("GIT_SSH") || k.eq_ignore_ascii_case("GIT_SSH_COMMAND")' \
        'k == "GIT_SSH" || k == "GIT_SSH_COMMAND"' \
  layer_b_and_git_read_a_variable_name_in_any_case
