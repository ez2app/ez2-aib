#!/usr/bin/env bash
# aib-knives: os=unix
# RS1–RS6: a safe and a host seat have no file tools; `Read` is refused in the one `--settings` they start with, beside what is
# there already (the status-line gate, the key helper), at every start. Each, broken, turns its test red on its own reason.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
u() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "seats::tests::$3" -- cargo test -p aibd --locked --lib "seats::tests::$3"; }
t() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail every_start_of_a_seat_with_no_file_tools_has_its_rule -- cargo test -p aibd --locked --test seat_one_settings; }
# RS1 the rule is not written (red on rule_not_there)
u '        deny.push("Read".into());' '        deny.push("Edit".into());' a_seat_with_no_file_tools_has_its_rule_in_its_one_settings
# RS2 a host seat is left out (red on mode_left_out)
u '    matches!(mode, "safe" | "host")' '    matches!(mode, "safe")' a_seat_with_no_file_tools_has_its_rule_in_its_one_settings
# RS3 the rule goes in a second --settings (red on settings_count)
u '        Some(i) => argv[i + 1] = v.to_string(),' '        Some(_) => argv.extend(["--settings".to_owned(), v.to_string()]),' a_seat_with_no_file_tools_has_its_rule_in_its_one_settings
# RS4 two --settings are taken as none (red on taken)
u '        _more => None,' '        _more => Some("{}".to_owned()),' settings_that_cannot_be_added_to_start_no_seat
# RS5 a start does not have the rule added (red on settings_not_json_at_open: the gate's file is still a path)
t '        && no_file_tools(mode)' '        && no_file_tools(mode) && mode.is_empty()'
# RS6 a seat picked up again with its conversation is left out (red on settings_count_after_aibd_starts_again)
t '        && no_file_tools(mode)' '        && no_file_tools(mode) && !req.argv.iter().any(|w| w == "--resume")'
