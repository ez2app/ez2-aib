#!/usr/bin/env bash
# aib-knives: os=unix   # HR8's test asks Windows for a real key, so it is ignored there; the rest run anywhere
# HR1-HR9: the system-wide keys' own process (aibd hotkey-run, aib_sys::hotkey): only an allowed key, three slots,
# no key twice, refused before anything is read, its version first, and no call that sees every key.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# literal paths, one-line anchors: xtask knife-anchors reads these
ks() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aib-sys --locked --lib "$4"; }
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --test hotkey_run "$4"; }
# HR1 Ctrl and a letter alone is taken (red on hotkey_shape)
ks crates/aib-sys/src/hotkey.rs '(alt || shift || meta).then_some(Combo {' '(alt || shift || meta || !rest.is_empty()).then_some(Combo {' hotkey::tests::a_key_needs_ctrl_and_one_more_and_one_spelling
# HR2 the Windows key is taken on Windows (red on hotkey_win_key)
ks crates/aib-sys/src/hotkey.rs '(mac || !c.meta) && ' '(mac || c.meta || !c.meta) && ' hotkey::tests::a_key_needs_ctrl_and_one_more_and_one_spelling
# HR3 the system's and the browsers' keys are taken (red on hotkey_taken_by_system)
ks crates/aib-sys/src/hotkey.rs '!taken.contains(&text)' '(!taken.contains(&text) || mac || !mac)' hotkey::tests::keys_the_system_and_browsers_use_are_refused
# HR4 one key in two slots (red on hotkey_args)
ks crates/aib-sys/src/hotkey.rs '!twice(0, 2) && ' '' hotkey::tests::the_arguments_are_exactly_three_slots_with_no_key_twice
# HR5 no key at all still starts (red on hotkey_args)
ks crates/aib-sys/src/hotkey.rs '(s.iter().any(Option::is_some) && ' '(s.len() == 3 && ' hotkey::tests::the_arguments_are_exactly_three_slots_with_no_key_twice
# HR6 every press is told, however fast (red on hotkey_pace)
ks crates/aib-sys/src/hotkey.rs '.is_none_or(|t| now.saturating_duration_since(t) >= GAP)' '.is_none_or(|t| now >= t)' hotkey::tests::presses_are_told_at_most_twice_a_second
# HR7 a wrong argument goes on as the plain program (red on not_refused)
kt crates/aibd/src/main.rs 'if aib_sys::hotkey::asked(&raw) {' 'if aib_sys::hotkey::asked(&raw) && raw.len() == 4 {' a_wrong_argument_ends_it_and_nothing_is_read_or_written
# HR8 the version is not said (red on no_version)
kt crates/aib-sys/src/hotkey.rs 'if !say(&format!("v {version}")) {' 'if version.is_empty() && !say(version) {' it_says_its_version_first_and_ends_with_its_stdin
# HR9 a call that sees every key is not looked for (red on key_watcher_found)
ks crates/aib-sys/src/test_only_calls.rs 'for n in names.iter().chain(&keys) {' 'for n in names.iter().chain(&keys[..1]) {' test_only_calls::the_guard_sees_a_name_planted_anywhere_but_the_measure_file
