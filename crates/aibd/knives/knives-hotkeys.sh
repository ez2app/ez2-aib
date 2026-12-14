#!/usr/bin/env bash
# aib-knives: os=unix   # hotkeys_page uses the seat-input harness (cfg(unix)), the stand-in is a shell script
# HP1-HP21: the shortcuts' settings, the second aibd treated as a stranger, and a press on its way to one page:
# off until turned on, no key twice, only known lines, only the built-in page used last, once, in time, under the
# pairing that opened the stream. Each, broken, turns its test red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# literal paths, one-line anchors: xtask knife-anchors reads these
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --test hotkeys_page "$4"; }
ka() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --test hotkeys_acts "$4"; }
# HP1 keys are held while the settings say off (red on still_on)
kl crates/aibd/src/hotkey_cfg.rs '(self.global.on && s.iter().any(|k| !k.is_empty())).then(|| {' '(s.iter().any(|k| !k.is_empty())).then(|| {' hotkey_cfg::tests::off_until_turned_on_and_kept_over_a_restart
# HP2 two actions share a key (red on odd_key_taken)
kl crates/aibd/src/hotkey_cfg.rs '        if twice {' '        if twice && used.is_empty() {' hotkey_cfg::tests::a_key_is_refused_when_it_cannot_be_or_another_has_it
# HP3 a file with an unfit key is taken (red on odd_file_on)
kl crates/aibd/src/hotkey_cfg.rs '        .filter(|h| h.check().is_ok())' '' hotkey_cfg::tests::a_file_that_is_not_right_in_every_part_is_off
# HP4 a page nobody used is told (red on unused_page_told)
kl crates/aibd/src/hotkey_pages.rs '            .filter(|p| p.used.is_some())' '' hotkey_pages::tests::only_the_page_used_last_is_told_and_none_before_it_says_so
# HP5 the page used first is told (red on wrong_page)
kl crates/aibd/src/hotkey_pages.rs '            .max_by_key(|p| p.used);' '            .min_by_key(|p| p.used);' hotkey_pages::tests::only_the_page_used_last_is_told_and_none_before_it_says_so
# HP6 another pairing says a page was used (red on other_pairing_spoke)
kl crates/aibd/src/hotkey_pages.rs 'self.open.iter_mut().find(|p| p.id == id && p.who == who)' 'self.open.iter_mut().find(|p| p.id == id || p.who.is_empty() && who.is_empty())' hotkey_pages::tests::another_pairing_cannot_speak_for_a_page
# HP7 another pairing takes the key (red on other_pairing_took)
kl crates/aibd/src/hotkey_pages.rs 'self.open.iter().any(|p| p.id == id && p.who == who)' 'self.open.iter().any(|p| p.id == id || p.who.is_empty() && who.is_empty())' hotkey_pages::tests::a_key_is_taken_once_in_time_by_its_page_under_its_pairing
# HP8 a key is taken after its three seconds (red on taken_late)
kl crates/aibd/src/hotkey_pages.rs 'w.number == number && now.saturating_duration_since(w.at) <= TAKE' 'w.number == number && now.saturating_duration_since(w.at) <= TAKE * 1000' hotkey_pages::tests::a_key_is_taken_once_in_time_by_its_page_under_its_pairing
# HP9 a key is taken twice (red on miss_said_wrongly, the line before taken_twice: same cause, the key was not cleared)
kl crates/aibd/src/hotkey_pages.rs '        if own && due {' '        if own && due && number.is_empty() {' hotkey_pages::tests::a_key_is_taken_once_in_time_by_its_page_under_its_pairing
# HP10 an unknown line is passed over (red on odd_line_taken)
kl crates/aibd/src/hotkeys.rs '        let one = one.ok_or("stopped")?;' '        let Some(one) = one else { continue };' hotkeys::tests::only_the_known_lines_are_taken
# HP11 an aibd of another version is listened to (red on other_version_heard)
kl crates/aibd/src/hotkeys.rs 'if line.strip_prefix("v ") != Some(version) {' 'if !line.starts_with("v ") && !version.is_empty() {' hotkeys::tests::another_version_is_not_listened_to
# HP12 presses may come as fast as they like (red on fast_presses_kept)
kl crates/aibd/src/hotkeys.rs '            if last.len() >= FAST {' '            if last.len() >= FAST * 100 {' hotkeys::tests::presses_too_fast_end_it
# HP13 it goes on after the keys were turned off (red on outlives_stop)
kl crates/aibd/src/hotkeys.rs '    if let Some(k) = old {' '    if let Some(k) = old.filter(|_| turn == 0) {' hotkeys::tests::the_second_aibd_is_held_ended_and_not_trusted
# HP14 it is started again for ever (red on started_for_ever)
kl crates/aibd/src/hotkeys.rs 'const STARTS: u8 = 3;' 'const STARTS: u8 = 4;' hotkeys::tests::the_second_aibd_is_held_ended_and_not_trusted
# HP15 a seat's token reads or sets the shortcuts (red on seat_reached_the_shortcuts)
ka crates/aibd/src/seat_input.rs '            if crate::hotkeys::is_act(&body) {' '            if crate::hotkeys::is_act(&body) && body.is_null() {' only_the_built_in_page_sets_the_shortcuts
# HP16 a user folder page does (red on user_page_reached_the_shortcuts)
ka crates/aibd/src/seat_input.rs '            if keys_from_user_page {' '            if keys_from_user_page && body.is_null() {' only_the_built_in_page_sets_the_shortcuts
# HP17 a user folder page's stream is told of keys (red on user_page_joined)
kt crates/aibd/src/hotkeys.rs 'a.preview || crate::seat_input::held_as_user_page(a).await {' 'a.preview {' a_press_goes_once_to_the_page_used_last
# HP18 a stream of one seat is told of keys (red on one_seat_stream_joined)
kt crates/aibd/src/hotkeys.rs '    if only || !a.confirmed' '    if !a.confirmed && only || !a.confirmed' a_press_goes_once_to_the_page_used_last
# HP19 a page that went away keeps its place (red on old_number_lives)
kt crates/aibd/src/hotkeys.rs '        lock(&PAGES).leave(&self.0);' '        lock(&PAGES).leave(&self.0[..3]);' a_press_goes_once_to_the_page_used_last
# HP20 a computer that takes no screenshot is offered a key for it (red on dead_key_offered)
kl crates/aibd/src/hotkey_cfg.rs '    if shot {' '    if shot || v.is_object() {' hotkey_cfg::tests::no_screenshot_key_where_aibd_takes_no_screenshot
# HP21 and a key for it is taken from the other programs (red on dead_key_held)
kl crates/aibd/src/hotkey_cfg.rs 'if shot { third } else { "" }' 'if shot || third.len() > 1 { third } else { "" }' hotkey_cfg::tests::no_screenshot_key_where_aibd_takes_no_screenshot
