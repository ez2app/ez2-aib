#!/usr/bin/env bash
# aib-knives: os=unix
# NW (08de5 12-03 無終端機第 4 段; 3e53b L1): the sign-in entry and the AIB shortcut start the no-window starter. An older
# setup's entry (the quoted aibd.exe) and shortcut (aibd.exe ctl web) are ours and are moved; anybody else's is left alone;
# Settings > Apps still runs aibd.exe setup --uninstall; a replaced entry that reads back wrong is put back and read back (NW10-11). The setup's stand-in runs on every platform. Mutants keep names used.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
ws() { python3 -I scripts/knife.py crates/aibd/src/winsetup.rs "$1" "$2" --expect-fail "winsetup::tests::$3" -- cargo test -p aibd --locked --lib "winsetup::tests::$3"; }
# NW1 an older setup's entry is somebody else's: an upgrade stops instead of moving it
ws '        v == self.run || v == self.exe' '        v == self.run || (false && v == self.exe) // knife' an_upgrade_moves_the_older_sign_in_entry_and_shortcut_to_the_starter
# NW2 any entry of that name counts as ours and is written over
ws '        v == self.run || v == self.exe' '        true || v == self.run || v == self.exe // knife' an_upgrade_moves_the_older_sign_in_entry_and_shortcut_to_the_starter
# NW3 the sign-in entry still starts aibd.exe with its console
ws '    ops.run_set(RUN_NAME, &c.run)' '    ops.run_set(RUN_NAME, &c.exe) // knife' the_setup_copies_pairs_writes_the_run_value_starts_and_opens_in_that_order
# NW4 the shortcut still points at aibd.exe
ws '            .shortcut_make(&link, &p.start, SHORTCUT_ARGS)' '            .shortcut_make(&link, &p.exe, SHORTCUT_ARGS) // knife' the_setup_puts_aib_on_the_desktop_and_in_the_start_menu
# NW5 an older setup's shortcut is somebody else's: never moved
ws '            || (same(&t, &p.exe) && a == SHORTCUT_ARGS_BEFORE))' '            || (false && same(&t, &p.exe) && a == SHORTCUT_ARGS_BEFORE)) // knife' an_upgrade_moves_the_older_sign_in_entry_and_shortcut_to_the_starter
# NW6 the uninstall leaves an older setup's entry behind
ws '        Some(v) if c.run_ours(&v) => {' '        Some(v) if v == c.run && c.run_ours(&v) => { // knife' uninstall_removes_an_older_setups_entry_and_shortcut
# NW7 Settings > Apps runs the starter instead of aibd.exe setup --uninstall
ws '    if let Err(e) = settings_entry(p, &c.exe, ops) {' '    if let Err(e) = settings_entry(p, &c.run, ops) { // knife' an_upgrade_moves_the_older_sign_in_entry_and_shortcut_to_the_starter
# NW8 status calls an older setup's entry somebody else's
python3 -I scripts/knife.py crates/aibd/src/clean_check.rs '        Some(v) if c.run_ours(&v) => Held::Ours,' '        Some(v) if v == c.run && c.run_ours(&v) => Held::Ours, // knife' --expect-fail clean_check::tests::a_run_value_not_ours_is_said_so -- cargo test -p aibd --locked --lib clean_check::tests::a_run_value_not_ours_is_said_so
# NW9 aibd's sign-in flag drifts from the starter's
python3 -I scripts/knife.py crates/aibd/src/winstart.rs 'pub const SIGNIN: &str = "--signin";' 'pub const SIGNIN: &str = "--sign-in"; // knife' --expect-fail winstart::tests::the_sign_in_flag_is_the_one_the_starter_knows -- cargo test -p aibd --locked --lib winstart::tests::the_sign_in_flag_is_the_one_the_starter_knows
# NW10 (c2f0b L1 on 0cca90625c) the older entry is not put back when the new one reads back wrong
ws '            let _ = ops.run_set(RUN_NAME, &c.exe);' '            let _ = (RUN_NAME, &c.exe); // knife' a_replaced_entry_that_reads_back_different_puts_the_older_one_back
# NW11 the put-back is not read back: a wrong one is said to be put back
ws '                Ok(Some(v)) if v == c.exe => PUT_BACK.to_owned(),' '                Ok(Some(v)) if true || v == c.exe => PUT_BACK.to_owned(), // knife' a_put_back_that_reads_back_different_is_said_so
# SI1 (第 4 段 third commit) selfcheck calls any aib-start.exe on disk the carried one
python3 -I scripts/knife.py crates/aibd/src/selfcheck.rs '        OnDisk::File(got) if *got == want => Row::new(N, Status::Ok, "the one this aibd carries"),' '        OnDisk::File(got) if true || *got == want => Row::new(N, Status::Ok, "the one this aibd carries"), // knife' --expect-fail selfcheck::starter_installed_tests::the_carried_starter_on_disk_is_ok_and_another_or_none_says_run_the_setup_again -- cargo test -p aibd --locked --lib selfcheck::starter_installed_tests::the_carried_starter_on_disk_is_ok_and_another_or_none_says_run_the_setup_again
# SI2 (3e53b / ebab8 21:49) an apply handler shows up and nothing outside the setup places the starter: the U3 guard goes red
python3 -I scripts/knife.py crates/aibd/src/update_stage.rs '//! anything, and no act reaches it yet (U3 puts it behind' '//! fn update_apply( stand-in for a U3 handler // knife' --expect-fail update_stage::tests::an_apply_handler_also_places_the_starter -- cargo test -p aibd --locked --lib update_stage::tests::an_apply_handler_also_places_the_starter
echo "KNIVES-OK winstart4 13"
