#!/usr/bin/env bash
# aib-knives: os=unix
# HO1–HO6 (6770f; Andy 11-28 08:3x「把上方的取消」; 3e53b PRE-READ-hud-off-3e53b-1128): with the countdown
# beside the fingerprint window gone, every system window still says its code and until when, each ask still
# raises its one window, and nothing of the countdown is back in aibd. HU4 / TH2–TH5 come over from the
# retired knives-touch-hud.sh / knives-45-touch-hud-r2.sh: they guard the system window's own words (N1).
# Each, broken, turns its own test red, and still builds under -D warnings (keep the use, give a
# wrong value). Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ho() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "owner_ok::tests::$3" \
        -- cargo test -p aibd --locked --lib "owner_ok::tests::$3"; }
hp() { python3 -I scripts/knife.py crates/aibd/src/pairing.rs "$1" "$2" --expect-fail "pairing::tests::$3" \
        -- cargo test -p aibd --locked --lib "pairing::tests::$3"; }
# HO1 the system window loses the ticket's code
ho '        pair_code(ticket)' '        pair_code(&ticket[..0]) // knife' with_no_countdown_each_ask_shows_one_system_window_with_its_code_and_until
# HO2 the system window loses until when
ho '        "對照碼 {} · {until},過了這張就作廢{hold}",' '        "對照碼 {} · {until:.0},過了這張就作廢{hold}", // knife' with_no_countdown_each_ask_shows_one_system_window_with_its_code_and_until
# HO3 a terminal pairing's window loses its short code
hp '        let why = crate::touch::window(' '        let short = String::new(); let why = crate::touch::window( // knife' with_no_countdown_pairing_windows_still_say_their_code_and_until
# HO3b a carried pairing's re-confirm window loses its code
hp '            &code,' '            &code[..0], // knife' with_no_countdown_pairing_windows_still_say_their_code_and_until
# HO4 a terminal pairing is confirmed with no window
hp '        let asked = presence.ask_until(&why, &msg, TOUCH_WINDOW);' '        let asked: Result<(), &'"'"'static str> = { let _ = (&why, &msg, &presence); Ok(()) }; // knife' with_no_countdown_pairing_windows_still_say_their_code_and_until
# HO4b a list is approved with no window
ho '            let got = me.presence.ask_until_keep(&why, &msg, limit, &mut sig);' '            let got: Result<(), &'"'"'static str> = { let _ = (&why, &msg, limit, &mut sig, &me.presence); Ok(()) }; // knife' with_no_countdown_each_ask_shows_one_system_window_with_its_code_and_until
# HO6 the countdown is called again at start
python3 -I scripts/knife.py crates/aibd/src/server.rs '                pairing.set_presence(p);' '                pairing.set_presence(p); // crate::touch_hud::turn_on(); knife' \
  --expect-fail owner_ok::tests::with_no_countdown_each_ask_shows_one_system_window_with_its_code_and_until \
  -- cargo test -p aibd --locked --lib owner_ok::tests::with_no_countdown_each_ask_shows_one_system_window_with_its_code_and_until
# HU4 one code for every ticket
ho '    params_sha256(ticket.as_bytes())[..4].to_ascii_uppercase()' '    params_sha256(&ticket.as_bytes()[..0])[..4].to_ascii_uppercase()' the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# TH2 the object and the code share a line
ho '"{}\n對象:{}\n{}\n單號 {}|參數 {}|{}",' '"{}\n對象:{} {}\n單號 {}|參數 {}|{}", // knife' the_window_has_four_lines_and_only_the_object_is_cut
# TH3 an object may write a code of its own
ho '    ("對照碼", "對·照碼"),' '    ("對照碼", "對照碼"), // knife' the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# TH4 (f163c REVIEW-touchhud M1) the window says how long from the request's own words
ho '    let p = params_sha256(&ask.params);' '    let p = params_sha256(&ask.params); let until = &format!("{until}{}", if ask.params.windows(8).any(|w| w == b"open_for") { " · 開放 15 分鐘" } else { "" }); // knife' the_window_has_four_lines_and_only_the_object_is_cut
# TH5 the object line is never cut
ho '    if c.len() <= RESOURCE_MAX {' '    if true { // knife' the_window_has_four_lines_and_only_the_object_is_cut
echo "hud-off knives: 12/12 bite"
