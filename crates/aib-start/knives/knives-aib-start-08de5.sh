#!/usr/bin/env bash
# aib-knives: os=unix
# AS (08de5 12-03; ebab8 15:06, 3e53b 15:05 point 3): aib-start takes --signin or nothing, starts only the
# installed aibd.exe with no link on the way, with CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP and nothing else,
# finds aibd's own data folder, and logs a refusal as an error. Every mutant keeps its names in use (-D warnings).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
as() { python3 -I scripts/knife.py crates/aib-start/src/lib.rs "$1" "$2" --expect-fail "tests::$3" -- cargo test -p aib-start --locked --lib "tests::$3"; }
# AS1 any single argument is taken as --signin
as '        [a] if a == SIGNIN => Ok(Mode::SignIn),' '        [a] if a == SIGNIN || !a.is_empty() => Ok(Mode::SignIn), // knife' only_signin_or_nothing_is_taken_and_nothing_is_passed_on
# AS2 a link on the way is followed
as '        if is_link(p) {' '        if is_link(p) && p.as_os_str().is_empty() { // knife' only_the_installed_aibd_is_started
# AS3 aibd gets a console window of its own
as 'pub const FLAGS: u32 = 0x0800_0000 | 0x0000_0200;' 'pub const FLAGS: u32 = 0x0800_0000 | 0x0000_0200 | 0x0000_0010; // knife' the_flags_give_no_window_and_a_group_of_its_own_and_nothing_else
# AS4 a roaming data folder that is not there is taken
as '        Some(r) if r != local && exists(&r) => Some(r),' '        Some(r) if r != local && (exists(&r) || true) => Some(r), // knife' the_data_folder_is_aibds_own_choice
# AS5 a refusal is logged as INFO
as '    let level = if outcome == "started" {' '    let level = if outcome == "started" || !outcome.is_empty() { // knife' the_record_is_one_json_line_with_what_was_said_escaped
echo "KNIVES-OK aib-start 5"
