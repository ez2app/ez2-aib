#!/usr/bin/env bash
# aib-knives: os=unix
# B3 slice 1「把主機交給一位夥伴管」slices 1-3 (c2f0b 11-28; IFACE-host-handoff-c2f0b-1128,
# 3e53b PRE-READ-host-b2b4-3e53b-1128 Q3): managed_hosts table, the partner key made by the
# system's ssh-keygen, managed_host_list / managed_host_candidates.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
st() { python3 -I scripts/knife.py crates/aib-store/src/managed_test.rs "$1" "$2" \
  --expect-fail "managed_test::tests::$3" -- cargo test -p aib-store --locked --lib "managed_test::tests::$3"; }
mt() { python3 -I scripts/knife.py crates/aibd/src/managed_test.rs "$1" "$2" \
  --expect-fail "managed_test::tests::$3" -- cargo test -p aibd --locked --lib "managed_test::tests::$3"; }
mw() { python3 -I scripts/knife.py crates/aibd/src/managed_host_web.rs "$1" "$2" \
  --expect-fail "managed_host_web::tests::$3" -- cargo test -p aibd --locked --lib "managed_host_web::tests::$3"; }
# HB1 a second row with a name already handed over is added (bites a_managed_host_is_added_once_read_back_and_taken_away)
st '            if taken.is_some() {' '            if taken.is_some() && taken.is_none() {' \
  a_managed_host_is_added_once_read_back_and_taken_away
# HB2 a kind other than test_container / server is stored (bites a_managed_host_is_added_once_read_back_and_taken_away)
st "            kind TEXT NOT NULL CHECK (kind IN ('test_container', 'server'))," '            kind TEXT NOT NULL,' \
  a_managed_host_is_added_once_read_back_and_taken_away
# HB3 the partner pair is made again on every call (bites the_partner_key_is_made_once_and_only_a_private_file_is_used)
mt '    if std::fs::symlink_metadata(&key).is_err() {' '    if !key.as_os_str().is_empty() {' \
  the_partner_key_is_made_once_and_only_a_private_file_is_used
# HB4 a .pub left without its key is overwritten (bites the_partner_key_is_made_once_and_only_a_private_file_is_used)
mt '            return Err("partner_key_half");' '            let _ = "partner_key_half";' \
  the_partner_key_is_made_once_and_only_a_private_file_is_used
# HB5 a partner key others can read is used (bites the_partner_key_is_made_once_and_only_a_private_file_is_used)
mt '    if !partner_key_perms_ok(&key) {' '    if !partner_key_perms_ok(&key) && key.as_os_str().is_empty() {' \
  the_partner_key_is_made_once_and_only_a_private_file_is_used
# HB6 another key's .pub is read as the partner's (bites the_partner_key_is_made_once_and_only_a_private_file_is_used)
mt '        && comment == Some(PARTNER_TAG)' '        && comment.is_some()' \
  the_partner_key_is_made_once_and_only_a_private_file_is_used
# HB7 the candidates are under a key the page does not read (bites candidates_say_name_os_and_why_not_never_where)
mt '    serde_json::json!({ "hosts": items })' '    serde_json::json!({ "items": items })' \
  candidates_say_name_os_and_why_not_never_where
# HB8 the list tells the page the key file and the whole key (bites a_listed_host_says_where_and_its_fingerprint_not_its_key_file)
mw '        "kind": h.kind, "source": h.source,' '        "kind": h.kind, "source": h.source, "key_path": h.key_path, "hostkey": h.hostkey,' \
  a_listed_host_says_where_and_its_fingerprint_not_its_key_file
# ---- B3 slice 2: the partner's line written / taken back through the owner's login ----
ow() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" \
  --expect-fail "owner_ok::tests::$3" -- cargo test -p aibd --locked --lib "owner_ok::tests::$3"; }
# HB9 a partner line with more words between the key and the mark is written (bites the_partner_line_goes_in_once_and_comes_out_alone)
mt 'case "$B" in ""|*[!A-Za-z0-9+/=]*) exit 3;; esac' 'case "$B" in "") exit 3;; esac' \
  the_partner_line_goes_in_once_and_comes_out_alone
# HB9b a from= with a list (or anything not one address) is written (bites the_partner_line_goes_in_once_and_comes_out_alone)
mt 'case "$A" in ""|*[!0-9A-Fa-f.:]*) exit 3;; esac' 'case "$A" in "") exit 3;; esac' \
  the_partner_line_goes_in_once_and_comes_out_alone
# HB10 the partner line is written again on a second add (bites the_partner_line_goes_in_once_and_comes_out_alone)
mt 'grep -qxF -- "$L" "$F" || printf "%s\n" "$L" >> "$F" || exit 4' 'printf "%s\n" "$L" >> "$F" || exit 4' \
  the_partner_line_goes_in_once_and_comes_out_alone
# HB11 a removal that left a partner line is taken as done (bites the_partner_line_goes_in_once_and_comes_out_alone)
mt '    (first.trim() == "REMOVED 0").then_some(rest)' '    first.starts_with("REMOVED").then_some(rest)' \
  the_partner_line_goes_in_once_and_comes_out_alone
# HB12 a machine answering with another host key is handed over (bites only_the_pinned_host_key_is_the_machine)
mw '    if read.is_empty() || read != pinned {' '    if read.is_empty() || pinned.is_empty() {' \
  only_the_pinned_host_key_is_the_machine
# HB13 the window says a handover whose line is not the partner shape (bites the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead)
ow '                if !crate::managed_test::valid_partner_line(line) {' '                if line.is_empty() {' \
  the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# ---- 3e53b PRE-READ-host-b2b4 r1 / REVIEW-hostb3 (M1, L1) ----
sin() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
  --expect-fail "managed_host_web::tests::$3" -- cargo test -p aibd --locked --lib "managed_host_web::tests::$3"; }
# HB14 the handoff kind is "anything but server" instead of a closed comparison (bites hm19_test_host_uses_dedicated_partner_key)
mt '    kind == KIND_TEST_CONTAINER' '    kind != "server"' \
  hm19_test_host_uses_dedicated_partner_key
# HB15 a server row (the host) is offered (bites only_test_containers_are_offered_and_receipt_machines_are_not_handed_over)
mw '        .filter(|h| crate::managed_test::handoff_target(&h.kind))' '        .filter(|h| !h.kind.is_empty())' \
  only_test_containers_are_offered_and_receipt_machines_are_not_handed_over
# HB16 a receipt machine of the trusted list is handed over (bites only_test_containers_are_offered_and_receipt_machines_are_not_handed_over)
mw 'pub const TRUSTED_HANDOFF_OPEN: bool = false;' 'pub const TRUSTED_HANDOFF_OPEN: bool = true;' \
  only_test_containers_are_offered_and_receipt_machines_are_not_handed_over
# HB17 a user folder page / carried pairing reads the managed hosts (bites managed_hosts_answer_the_built_in_page_in_this_pairing_only)
sin $'                return crate::managed_host_web::refuse_page_only();\n            }\n            let by = format!("page:{}", hex(&page.digest[..8]));' \
  $'                let _ = crate::managed_host_web::refuse_page_only(); // knife\n            }\n            let by = format!("page:{}", hex(&page.digest[..8]));' \
  managed_hosts_answer_the_built_in_page_in_this_pairing_only
# ---- B3 slice 3: host seats (claude only, no built-in, no settings file, fingerprinted with every host) ----
so() { python3 -I scripts/knife.py crates/aib-seatopen/src/pipe.rs "$1" "$2" \
  --expect-fail "pipe::tests::$3" -- cargo test -p aib-seatopen --locked --lib "pipe::tests::$3"; }
se() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail "seats::tests::$3" -- cargo test -p aibd --locked --lib "seats::tests::$3"; }
# HB18 a host seat keeps claude's built-in tools (bites a_host_claude_seat_gets_no_built_in_tool_and_no_settings_file)
so '            if mode == "safe" || mode == "host" {' '            if mode == "safe" {' \
  a_host_claude_seat_gets_no_built_in_tool_and_no_settings_file
# HB19 a host seat loads project / local settings (bites a_host_claude_seat_gets_no_built_in_tool_and_no_settings_file)
so '                    a[i + 1] = String::new();' '                    let _ = i;' \
  a_host_claude_seat_gets_no_built_in_tool_and_no_settings_file
# HB20 a seat's hosts are added to after its open (bites a_seat_gets_its_hosts_once_and_loses_one_taken_back)
st '            if had > 0 {' '            if had > 99 {' \
  a_seat_gets_its_hosts_once_and_loses_one_taken_back
# HB21 a host taken back stays with a seat (bites a_seat_gets_its_hosts_once_and_loses_one_taken_back)
st '            conn.execute("DELETE FROM seat_hosts WHERE host_id = ?1", [&id])?;' '            let _ = &id;' \
  a_seat_gets_its_hosts_once_and_loses_one_taken_back
# HB22 the open's ticket is not bound to every host (bites a_host_seat_ask_is_bound_to_every_host_and_the_whole_open)
mw '        "persona_name": persona_name, "mode": "host", "hosts": hs,' '        "persona_name": persona_name, "mode": "host", "hosts": hs.len(),' \
  a_host_seat_ask_is_bound_to_every_host_and_the_whole_open
# HB23 a server row (the host) is assigned to a seat (bites a_host_seat_ask_is_bound_to_every_host_and_the_whole_open)
mw '            .all(|h| crate::managed_test::handoff_target(&h.kind))' '            .any(|h| crate::managed_test::handoff_target(&h.kind))' \
  a_host_seat_ask_is_bound_to_every_host_and_the_whole_open
# HB24 the window names only one of the hosts (bites the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead)
ow $'                each.len(),\n                each.join("、")' $'                each.len(),\n                each.first().cloned().unwrap_or_default() // knife' \
  the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# HB25 the token path opens a host seat (bites a_host_seat_opens_from_the_page_with_hosts_only)
se '        from_page && hosts > 0' '        (from_page || !from_page) && hosts > 0' \
  a_host_seat_opens_from_the_page_with_hosts_only
# ---- B3 slice 4 (part 1): the jump configuration file (3e53b 11-28 21:52) and N1 ----
hj() { python3 -I scripts/knife.py crates/aibd/src/host_jump.rs "$1" "$2" \
  --expect-fail "host_jump::tests::$3" -- cargo test -p aibd --locked --lib "host_jump::tests::$3"; }
# HB26 the jump's ssh may use the agent (bites both_blocks_pin_what_a_direct_connection_pins)
hj '        "IdentityAgent none".into(),' '        "IdentityAgent SSH_AUTH_SOCK".into(),' \
  both_blocks_pin_what_a_direct_connection_pins
# HB27 the agent is forwarded through the jump (bites both_blocks_pin_what_a_direct_connection_pins)
hj '        "ForwardAgent no".into(),' '        "ForwardAgent yes".into(),' \
  both_blocks_pin_what_a_direct_connection_pins
# HB28 the jump's block may take a proxy command from elsewhere (bites both_blocks_pin_what_a_direct_connection_pins)
hj '            o.push("ProxyCommand none".into());' '            o.push("Compression no".into());' \
  both_blocks_pin_what_a_direct_connection_pins
# HB29 the container is reached straight, not through the jump (bites both_blocks_pin_what_a_direct_connection_pins)
hj '        Some(j) => o.push(format!("ProxyJump {j}")),' '        Some(j) => o.push(format!("ProxyJump none # {j}")),' \
  both_blocks_pin_what_a_direct_connection_pins
# HB30 a run file is written over an existing one (bites a_run_writes_private_files_ssh_reads_alone_and_removes_them)
hj '    o.write(true).create_new(true);' '    o.write(true).create(true).truncate(true);' \
  a_run_writes_private_files_ssh_reads_alone_and_removes_them
# HB31 a run file others can read (bites a_run_writes_private_files_ssh_reads_alone_and_removes_them)
hj '        o.mode(0o600);' '        o.mode(0o644);' \
  a_run_writes_private_files_ssh_reads_alone_and_removes_them
# HB32 the config file stays after the run (bites a_run_writes_private_files_ssh_reads_alone_and_removes_them)
hj '        let _ = std::fs::remove_file(&self.config);' '        let _ = &self.config;' \
  a_run_writes_private_files_ssh_reads_alone_and_removes_them
# HB33 the run file's known hosts is not the one-run file (bites both_blocks_pin_what_a_direct_connection_pins)
hj '        format!("UserKnownHostsFile {}", ssh_quoted(known_hosts)),' '        format!("UserKnownHostsFile ~/.ssh/known_hosts{}", if known_hosts.as_os_str().is_empty() { "x" } else { "" }),' \
  both_blocks_pin_what_a_direct_connection_pins
# HB34 a non-container kind gets the partner key (bites hm19_test_host_uses_dedicated_partner_key)
mt '    handoff_target(kind).then(|| partner_key_path(data))' '    (handoff_target(kind) || !kind.is_empty()).then(|| partner_key_path(data))' \
  hm19_test_host_uses_dedicated_partner_key
# ---- IFACE-host-handoff r1: a container's jump (via / hop_user) ----
# HB35 a container jumps through another container (bites a_container_jumps_only_through_a_listed_server)
st '                if k.as_deref() != Some("server") {' '                if k.is_none() {' \
  a_container_jumps_only_through_a_listed_server
# HB36 a server is stored with a jump (bites a_container_jumps_only_through_a_listed_server)
st "                OR (via IS NOT NULL AND hop_user IS NOT NULL AND kind = 'test_container'))" "                OR (via IS NOT NULL AND hop_user IS NOT NULL))" \
  a_container_jumps_only_through_a_listed_server
# ---- B3 slice 4 part 2: host_exec (resolve, address, run, files, log) ----
hx() { python3 -I scripts/knife.py crates/aibd/src/host_exec.rs "$1" "$2" \
  --expect-fail "host_exec::tests::$3" -- cargo test -p aibd --locked --lib "host_exec::tests::$3"; }
# HX1 a server assigned to a seat is reached (bites a_seat_reaches_its_own_containers_only_and_through_a_listed_server)
hx '        if !crate::managed_test::handoff_target(&row.kind) {' '        if row.kind.is_empty() {' \
  a_seat_reaches_its_own_containers_only_and_through_a_listed_server
# HX2 a container is reached through a jump that is no longer a server (bites a_seat_reaches_its_own_containers_only_and_through_a_listed_server)
hx '                if h.kind != "server" {' '                if h.kind.is_empty() {' \
  a_seat_reaches_its_own_containers_only_and_through_a_listed_server
# HX3 any of the seat's hosts answers for any name (bites a_seat_reaches_its_own_containers_only_and_through_a_listed_server)
hx '        if row.id != host && row.name != host {' '        if row.id.is_empty() || host.is_empty() {' \
  a_seat_reaches_its_own_containers_only_and_through_a_listed_server
# HX4 the address is not checked again (bites a_seat_reaches_its_own_containers_only_and_through_a_listed_server)
hx '    crate::host_addr::host_ok(ip, own).map_err(|_| "host_addr_refused")?;' '    let _ = (ip, own);' \
  a_seat_reaches_its_own_containers_only_and_through_a_listed_server
# HX5 the output is not capped (bites a_run_is_capped_timed_and_stopped_from_outside)
hx '        let _ = r.by_ref().take(OUT_CAP as u64).read_to_end(&mut b);' '        let _ = r.by_ref().take(u64::MAX).read_to_end(&mut b);' \
  a_run_is_capped_timed_and_stopped_from_outside
# HX6 a run is not stopped at its time (bites a_run_is_capped_timed_and_stopped_from_outside)
hx '            break Some("timeout");' '            continue;' \
  a_run_is_capped_timed_and_stopped_from_outside
# HX7 a take-back does not stop the run (bites a_run_is_capped_timed_and_stopped_from_outside)
hx '        if let Some(why) = stop.reason() {' '        if let Some(why) = stop.reason().filter(|_| false) {' \
  a_run_is_capped_timed_and_stopped_from_outside
# HX8 the run's files stay (bites a_run_hands_ssh_one_file_removes_it_and_logs_the_command_only)
hx '    drop(files);' '    std::mem::forget(files);' \
  a_run_hands_ssh_one_file_removes_it_and_logs_the_command_only
# HX9 retired (3e53b REVIEW-hostexec L2): the row is written before the run and its end sets
# rc / stopped only (host_exec_log_end), so no output can reach it; the test still checks it
# HX10 the log keeps the whole command (bites a_run_keeps_the_command_start_and_how_it_ended_only)
st '        if command.len() > LOG_COMMAND_MAX {' '        if command.len() > usize::MAX - 1 {' \
  a_run_keeps_the_command_start_and_how_it_ended_only
# HX11 a seat reads more than 20 runs (bites a_run_keeps_the_command_start_and_how_it_ended_only)
st '        let n = i64::try_from(limit.clamp(1, LOG_LIST_MAX)).unwrap_or(1);' '        let n = i64::try_from(limit.max(1)).unwrap_or(1);' \
  a_run_keeps_the_command_start_and_how_it_ended_only
# ---- B3 slice 4 part 3: the seat act and the tools ----
# HX12 every seat gets the host tools (bites a_seat_gets_aibds_one_server_and_its_two_tools_only)
se '    if crate::host_exec::mode_may_exec(Some(mode)) {' '    if !mode.is_empty() {' \
  a_seat_gets_aibds_one_server_and_its_two_tools_only
# HX13 a seat of any mode runs host commands (bites the_body_is_host_command_and_time_only_for_a_host_seat)
hx '    mode == Some("host")' '    mode.is_some()' \
  the_body_is_host_command_and_time_only_for_a_host_seat
# HX14 the body may name another seat (bites the_body_is_host_command_and_time_only_for_a_host_seat)
hx '        .all(|k| matches!(k.as_str(), "type" | "host" | "command" | "timeout_s"))' '        .all(|k| !k.is_empty())' \
  the_body_is_host_command_and_time_only_for_a_host_seat
# ---- 3e53b REVIEW-hostexec L1-L3 / N1 ----
# HX15 a run stopped while being got ready starts anyway (bites a_run_is_capped_timed_and_stopped_from_outside)
hx '        return none(Some(why), false);' '        let _ = why;' \
  a_run_is_capped_timed_and_stopped_from_outside
# HX16 a seat runs more than four at once (bites a_seat_runs_at_most_four_at_once)
hx '        if mine >= SEAT_MAX || r.len() >= ALL_MAX {' '        if mine == usize::MAX || r.len() >= ALL_MAX {' \
  a_seat_runs_at_most_four_at_once
# HX17 the run is registered without its host, a take-back misses it (bites a_run_hands_ssh_one_file_removes_it_and_logs_the_command_only)
hx '    reg.set_host(&first.target.id);' '    let _ = &first.target.id;' \
  a_run_hands_ssh_one_file_removes_it_and_logs_the_command_only
# HX18 the row is not written as running before the run (bites a_run_hands_ssh_one_file_removes_it_and_logs_the_command_only)
hx '            stopped: Some(RUNNING_WORD.to_owned()),' '            stopped: None,' \
  a_run_hands_ssh_one_file_removes_it_and_logs_the_command_only
# HX19 a stopped run's files are not cleared at start-up (bites aibd_clears_left_run_files_at_start_up)
python3 -I scripts/knife.py crates/aibd/src/server.rs \
  '    match crate::host_jump::clear_stale(&crate::host_jump::run_files_dir(&dirs.data_dir())) {' '    match 0usize {' \
  --expect-fail "host_jump::tests::aibd_clears_left_run_files_at_start_up" -- cargo test -p aibd --locked --lib "host_jump::tests::aibd_clears_left_run_files_at_start_up"
# ---- paths with a blank (3e53b / ebab8 11-28: a Mac's aibd folder is under Application Support) ----
th() { python3 -I scripts/knife.py crates/aibd/src/trusted_hosts.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "trusted_hosts::tests::$3"; }
hs() { python3 -I scripts/knife.py crates/aibd/src/host_ssh.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "host_ssh::tests::$3"; }
ta() { python3 -I scripts/knife.py crates/aibd/src/test_host_add.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "test_host_add::tests::$3"; }
# HQ1 a path is handed to ssh without quotes (bites ssh_reads_a_quoted_path_with_a_blank_as_one_path)
th '    format!("\"{}\"", p.display())' '    p.display().to_string()' \
  ssh_reads_a_quoted_path_with_a_blank_as_one_path
# HQ2 a double quote in a path is taken, breaking out of the quotes (bites a_path_with_a_blank_is_quoted_and_a_quote_is_refused)
th "        && !s.chars().any(|c| c.is_control() || \"%\$\\\"'#\".contains(c))" "        && !s.chars().any(|c| c.is_control() || \"%\$'#\".contains(c))" \
  a_path_with_a_blank_is_quoted_and_a_quote_is_refused
# HQ3 a trailing backslash (which eats the closing quote) is taken (bites a_path_with_a_blank_is_quoted_and_a_quote_is_refused)
th "        && !s.ends_with('\\\\')" "        && !s.is_empty()" \
  a_path_with_a_blank_is_quoted_and_a_quote_is_refused
# HQ4 the jump file's key line is unquoted (bites a_run_writes_private_files_ssh_reads_alone_and_removes_them)
hj '        format!("IdentityFile {}", ssh_quoted(t.key)),' '        format!("IdentityFile {}", t.key.display()),' \
  a_run_writes_private_files_ssh_reads_alone_and_removes_them
# HQ5 host_ssh's known-hosts option is unquoted (bites the_ssh_command_is_pinned_and_goes_to_the_checked_address)
hs '            crate::trusted_hosts::ssh_quoted(known_hosts)' '            known_hosts.display()' \
  the_ssh_command_is_pinned_and_goes_to_the_checked_address
# HQ6 the owner login's key option is unquoted (bites the_login_takes_no_config_and_spells_every_value_out)
ta '        format!("IdentityFile={}", trusted_hosts::ssh_quoted(identity)),' '        format!("IdentityFile={}", m.identity_file),' \
  the_login_takes_no_config_and_spells_every_value_out
# HQ7 ssh_args' known-hosts option is unquoted (bites every_ssh_reads_only_the_list_and_trusts_only_its_keys)
th '        format!("UserKnownHostsFile={}", ssh_quoted(known_hosts)),' '        format!("UserKnownHostsFile={}", known_hosts.display()),' \
  every_ssh_reads_only_the_list_and_trusts_only_its_keys
# HX20 a take-back leaves the host's runs going (bites a_take_back_and_a_seat_close_stop_their_runs)
python3 -I scripts/knife.py crates/aibd/src/managed_host_web.rs \
  '        crate::host_exec::stop_host(&row.id);' '        let _ = &row.id;' \
  --expect-fail "host_exec::tests::a_take_back_and_a_seat_close_stop_their_runs" -- cargo test -p aibd --locked --lib "host_exec::tests::a_take_back_and_a_seat_close_stop_their_runs"
# HX21 a closed seat's runs keep going (bites a_take_back_and_a_seat_close_stop_their_runs)
python3 -I scripts/knife.py crates/aibd/src/sessions.rs \
  '                crate::host_exec::stop_seat(seat);' '                let _ = seat;' \
  --expect-fail "host_exec::tests::a_take_back_and_a_seat_close_stop_their_runs" -- cargo test -p aibd --locked --lib "host_exec::tests::a_take_back_and_a_seat_close_stop_their_runs"
