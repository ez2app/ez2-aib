#!/usr/bin/env bash
# aib-knives: os=unix   # rail_cfg_page uses the seat-input harness (cfg(unix)); the lib tests run anywhere
# RC1-RC8: the glass sidebar's settings, kept by aibd (rail_status / rail_set): only its choices are taken, all of
# a set or none, the other settings stay, an odd file is the default, and a seat's token or a user folder page
# neither reads nor changes them. Each, broken, turns its test red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail only_the_built_in_page_changes_the_sidebar \
  -- cargo test -p aibd --locked --test rail_cfg_page only_the_built_in_page_changes_the_sidebar; }
# RC1 any number of minutes is taken (red on odd_taken)
kl crates/aibd/src/rail_cfg.rs 'v.as_u64().filter(|n| IDLE.contains(n))?' 'v.as_u64().filter(|n| IDLE.contains(n) || *n > 0)?' rail_cfg::tests::only_the_choices_are_taken
# RC2 a setting it does not know is passed over, not refused (red on odd_taken)
kl crates/aibd/src/rail_cfg.rs '            _ => return None,' '            _ => {}' rail_cfg::tests::only_the_choices_are_taken
# RC3 the settings not in the body go back to the default (red on other_field_lost)
kl crates/aibd/src/rail_cfg.rs '    let mut r = read(data);' '    let mut r = Rail { idle: read(data).idle, ..Rail::default() };' rail_cfg::tests::kept_over_a_restart_and_the_rest_stays
# RC4 a file that is not this one is taken (red on foreign_taken)
kl crates/aibd/src/rail_cfg.rs '.filter(|v| v["schema"] == SCHEMA)' '.filter(|v| v["schema"] != "")' rail_cfg::tests::an_odd_file_is_the_default
# RC5 a file of any size is read (red on large_read)
kl crates/aibd/src/rail_cfg.rs 'm.is_file() && m.len() <= 4096' 'm.is_file()' rail_cfg::tests::an_odd_file_is_the_default
# RC6 a seat's token sets the sidebar or gets another answer than page_only (red on seat_changed_the_sidebar, the line before seat_not_told_page_only: the gate after it answers 400, so the sidebar still is not set)
kt crates/aibd/src/seat_input.rs '            if crate::rail_cfg::is_act(&body) {' '            if crate::rail_cfg::is_act(&body) && body.is_null() {'
# RC8 a seat's token is refused in words that do not say only the page may (red on seat_not_told_page_only)
kt crates/aibd/src/seat_input.rs $'            if crate::rail_cfg::is_act(&body) {\n                return refuse(\n                    StatusCode::FORBIDDEN,\n                    "page_only",' \
  $'            if crate::rail_cfg::is_act(&body) {\n                return refuse(\n                    StatusCode::FORBIDDEN,\n                    "refused",'
# RC7 a user folder page sets it (red on user_page_changed_the_sidebar)
kt crates/aibd/src/seat_input.rs '            if rail_from_user_page {' '            if rail_from_user_page && body.is_null() {'
