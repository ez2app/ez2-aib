#!/usr/bin/env bash
# aib-knives: os=unix
# aib-accept's browser and the 先不做 walk (做法-真畫面走一遍-9ad07 r3), the parts that need no browser: each
# rule, broken, turns its own test red. Run from the repo root.
set -eu
umask 022
ab() { python3 -I scripts/knife.py crates/aib-accept/src/browser.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-accept --locked --lib "browser::tests::$3"; }
aw() { python3 -I scripts/knife.py crates/aib-accept/src/bin/aib-accept-devflow.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-accept --locked --bin aib-accept-devflow "tests::$3"; }
# ABK1 a ping left unanswered
ab '                PING => self.send(PONG, &f.body)?,' '                PING => {} // knife' \
   parts_are_put_together_and_a_ping_is_answered
# ABK2 a masked frame from the browser taken
ab '    if b & 0x80 != 0 {' '    if b & 0x80 != 0 && false { // knife' a_broken_frame_is_refused
# ABK3 a message as long as it likes, in parts
ab '                    if all.len() > self.max {' '                    if all.len() > usize::MAX - 1 { // knife' \
   a_broken_frame_is_refused
# ABK4 the keychain of the person who runs it
ab '        "macos" => out.push("--use-mock-keychain".into()),' '        "macos" => {} // knife' \
   the_switches_keep_the_walls_up
# ABK5 the browser's own sandbox taken down
ab '            "--disable-breakpad",
            "--no-proxy-server",' '            "--no-sandbox", // knife
            "--no-proxy-server",' the_switches_keep_the_walls_up
# ABK6 any path out of the port's file
ab '    if id.is_empty() || !id.bytes().all(word) {' '    if id.is_empty() && !id.bytes().all(word) { // knife' \
   the_port_file_is_read_strictly
# ABK7 the credential left in what is said
ab '        out = out.replace(s.as_str(), "[credential]");' '        out = out.replace(s.as_str(), s.as_str()); // knife' \
   a_credential_is_taken_out_of_every_line
# ABK8 a failed request less than meant let through
ab '        .filter(|(_, n)| *n != 0)' '        .filter(|(_, n)| *n > 0) // knife' \
   one_more_and_one_less_are_both_said
# ABK9 an address that only begins as ours
ab "            rest.is_some_and(|r| r.is_empty() || r.starts_with(['/', '?', '#']))" \
   '            rest.is_some() // knife' an_address_outside_is_told
# ABK10 an answer in time is enough, the walk's end is not looked at
ab '    match now < until {' '    match now < until || true { // knife' nothing_is_asked_after_the_time_is_over
# ABK11 the profile left is not said beside the port
ab '    if !gone {' '    if !gone && port { // knife' all_that_stays_is_said
# AWK1 a claude in the run's own home not looked for
aw '    for dir in std::env::split_paths(path).chain([own]) {' \
   '    let _ = own; for dir in std::env::split_paths(path) { // knife' an_ai_program_is_found_wherever_aibd_looks
# AWK2 a task at rest taken for one at work
aw '        .any(|s| s["cell"] == cell && s["since"].is_object());' \
   '        .any(|s| s["cell"] == cell); // knife' a_task_at_rest_is_not_at_work
# AWK3 any 404 let by as the browser's own ask
aw '        && a.url.strip_prefix(origin) == Some("/favicon.ico")' \
   '        && a.url.starts_with(origin) // knife' only_the_browsers_own_icon_is_let_by
# AWK4 a credential in the browser's own words let by
aw '    if without(&text, secrets) == text {' '    if without(&text, secrets) == text || true { // knife' \
   a_credential_in_the_browsers_own_words_is_red
