#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# LR1-LR32 (6770f 12-06, PLAN-host-login-gate-6770f-1205 r1 part e; GAP-host-manage-GA-08de5-1205 判準 1-5; r2 c2f0b
# REVIEW-lgreport-83efcdcbfa M1 / M2 / N1; r3 c2f0b REVIEW-lgreport-r2-10f9065e91 M1 / M2, f163c r2 M; r4 f163c r3 L1 / N1 / N2, c2f0b r3 N1 / N2): every rule of `aib-cloud-host login-gate report` that keeps the gate from
# enforce is bitten by its own test. Each knife must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
lr() { python3 -I scripts/knife.py crates/aib-cloud-host/src/logingatereport.rs "$1" "$2" \
         --expect-fail "logingatereport::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "logingatereport::tests::$3"; }
# LR1 a login around the gate (sshd counted more) is not red
lr 'if accepted != lines {' 'if false && accepted != lines {' a_login_around_the_gate_is_red
# LR2 a red gate line is not red
lr 'if !red_reasons.is_empty() {' 'if false && !red_reasons.is_empty() {' a_red_line_is_red
# LR3 the journal is not asked for sshd-session (OpenSSH 9.8+: every Accepted line is missed; c2f0b M1)
lr '["sshd", "sshd-session", "sshd-auth"]' '["sshd", "sshd", "sshd-auth"]' the_journal_is_asked_for_sshd_session_too
# LR4 a non-root login counts as a root login
lr 'w.next() == Some("root")' 'w.next().is_some()' the_journal_counts_root_logins_only
# LR5 a yellow line does not keep it from enforce
lr 'let ready = !red && !yellow &&' 'let ready = !red && (true || !yellow) &&' a_yellow_line_keeps_it_from_enforce
# LR6 fewer than ten greens is ready
lr '&& green >= GREEN_MIN &&' '&& (true || green >= GREEN_MIN) &&' too_few_greens_or_a_missing_kind_is_not_ready
# LR7 greens of one kind only is ready
lr 'green >= GREEN_MIN && kinds_ok;' 'green >= GREEN_MIN && (true || kinds_ok);' too_few_greens_or_a_missing_kind_is_not_ready
# LR8 lines before the window are counted
lr '.filter(|g| g.at >= since)' '.filter(|g| g.at >= since || true)' lines_before_the_window_are_not_counted
# LR9 the gate without restrict counts as the gate (ssh -N forwards; c2f0b N1)
lr '&& options.iter().any(|o| o == "restrict");' '&& (true || options.iter().any(|o| o == "restrict"));' \
   authorized_keys_lines_show_the_gate_and_never_the_key
# LR10 only the first key file is read (authorized_keys2; c2f0b M2)
lr 'for f in get("authorizedkeysfile").split_whitespace() {' 'for f in get("authorizedkeysfile").split_whitespace().take(1) {' \
   a_key_in_authorized_keys2_around_the_gate_is_red
# LR11 a key not forced to the gate is not red
lr 'for k in ks.iter().filter(|k| !k.gate) {' 'for k in ks.iter().filter(|k| !k.gate && false) {' \
   a_key_in_authorized_keys2_around_the_gate_is_red
# LR12 a key file that cannot be read is taken as empty
lr '.push(format!("{path}: a key file that cannot be read ({e})")),' '.retain(|_| { let _ = &e; true }),' \
   a_key_file_that_cannot_be_read_is_red
# LR13 an AuthorizedKeysCommand / AuthorizedPrincipalsCommand is not red
lr 'if get(k) != "none" {' 'if false && get(k) != "none" {' a_key_command_is_red
# LR14 certificate authorities without a principals file are not red
lr 'if pf == "none" {' 'if false && pf == "none" {' certificates_for_root_must_be_forced_to_the_gate
# LR15 a principal line not forced to the gate is not red
lr 'if bad > 0 {' 'if false && bad > 0 {' certificates_for_root_must_be_forced_to_the_gate
# LR16 an sshd with any root setting but yes is taken as closed
lr 'if get("permitrootlogin") == "no" {' 'if get("permitrootlogin") != "yes" {' \
   a_key_in_authorized_keys2_around_the_gate_is_red
# LR17 no sshd judged is not red
lr 'if routes.is_empty() {' 'if false && routes.is_empty() {' no_sshd_judged_is_red
# LR18 a way in around the gate is not red
lr 'for w in &r.red {' 'for w in r.red.iter().filter(|_| false) {' a_way_in_around_the_gate_is_red
# LR19 a listener's -f file is not read (the second sshd is judged with the first one's settings)
lr '.position(|w| *w == "-f")' '.position(|w| *w == "-F")' only_the_hosts_own_root_sshd_is_a_listener
# LR20 any program named sshd is a listener (c2f0b r2 M1)
lr 'if exe != SSHD_BIN || mnt.is_empty()' 'if (false && exe != SSHD_BIN) || mnt.is_empty()' only_the_hosts_own_root_sshd_is_a_listener
# LR21 a CT's sshd (another mount namespace) is a listener of the host (c2f0b r2 M1)
lr '|| mnt != init_mnt {' '|| (false && mnt != init_mnt) {' only_the_hosts_own_root_sshd_is_a_listener
# LR22 an sshd not run by root is a listener
lr 'if uid != Some("0") {' 'if false && uid != Some("0") {' only_the_hosts_own_root_sshd_is_a_listener
# LR23 a keyless way in for root is not red (c2f0b r2 M2)
lr 'if get(k) == "yes" {' 'if false && get(k) == "yes" {' root_with_a_keyless_way_in_is_red
# LR24 permitrootlogin yes is not looked at
lr 'if get("permitrootlogin") == "yes" {' 'if get("permitrootlogin") == "never" {' root_with_a_keyless_way_in_is_red
# LR25 a Match block is not red (f163c r2 M)
lr '"match" => out.push(format!(' '"match-never" => out.push(format!(' a_match_block_anywhere_in_the_settings_is_red
# LR26 an Include is not followed (a Match in sshd_config.d is missed)
lr '"include" => {' '"include-never" => {' a_match_block_anywhere_in_the_settings_is_red
# LR27 a missing main settings file is taken as empty
lr 'Ok(None) if depth > 0 => return,' 'Ok(None) if depth > 0 || true => return,' settings_that_cannot_be_followed_are_red
# LR28 an Include folder that cannot be listed is taken as empty
lr 'Err(e) => out.push(format!("{path}: Include {pat}: the folder cannot be listed ({e})")),' 'Err(e) => { let _ = e; }' \
   settings_that_cannot_be_followed_are_red
# LR29 an Include pattern in a folder name is taken as a plain path
lr "if dir.contains(['*', '?', '['])" "if false && dir.contains(['*', '?', '['])" settings_that_cannot_be_followed_are_red
# LR30 Keyword=value is not split at = (Include=/x and Match=... are missed; f163c r3 L1)
lr ".find(|c: char| c.is_whitespace() || c == '=')" ".find(|c: char| c.is_whitespace())" \
   keyword_equals_value_is_read_like_keyword_space_value
# LR31 a name with two * is not red (it was followed by nothing; f163c r3 N1)
lr "|| name.matches('*').count() > 1" "|| (false && name.matches('*').count() > 1)" settings_that_cannot_be_followed_are_red
# LR32 a replaced sshd program (deleted) is not told apart (f163c r3 N2)
lr '} else if exe.strip_prefix(SSHD_BIN) == Some(" (deleted)") {' '} else if false && exe.strip_prefix(SSHD_BIN) == Some(" (deleted)") {' \
   a_replaced_sshd_program_is_told_apart
echo "knives-cloud-host-lgreport-6770f: all 32 bit"
