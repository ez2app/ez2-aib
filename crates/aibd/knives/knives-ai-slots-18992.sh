#!/usr/bin/env bash
# aib-knives: os=unix
# AJ1–AJ11 (9ad07 DESIGN-r40-ai-slots §6 / §9, 39ac5 12-16): a slot's own icon is kept as the
# cleaner writes it, from the built-in page in this pairing only, read by it and a carried
# pairing's page only; ai_slots takes its shape only. Run from the repo root; -eo pipefail like
# GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
it() { python3 -I scripts/knife.py "crates/aibd/src/$1" "$2" "$3" \
  --expect-fail a_slots_icon_is_kept_cleaned_and_read_by_the_page_only \
  -- cargo test -p aibd --locked --test slot_icons a_slots_icon_is_kept_cleaned_and_read_by_the_page_only; }
si() { python3 -I scripts/knife.py crates/aibd/src/slot_icons.rs "$1" "$2" \
  --expect-fail "slot_icons::tests::$3" \
  -- cargo test -p aibd --locked --lib "slot_icons::tests::$3"; }
pp() { python3 -I scripts/knife.py crates/aibd/src/page_prefs.rs "$1" "$2" \
  --expect-fail page_prefs::tests::the_ai_slots_take_their_shape_only \
  -- cargo test -p aibd --locked --lib page_prefs::tests::the_ai_slots_take_their_shape_only; }
# AJ1 a carried pairing keeps an icon (red on carried_keeps)
it seat_input.rs '            if user_page_keeps_no_icon || page.carried {' \
   '            if user_page_keeps_no_icon || (page.carried && false) {'
# AJ2 a user folder page keeps an icon (red on user_page_keeps)
it seat_input.rs '            if user_page_keeps_no_icon || page.carried {' \
   '            if (user_page_keeps_no_icon && false) || page.carried {'
# AJ3 a user folder page reads an icon (red on user_page_reads)
it slot_icons.rs '    if page.preview || crate::seat_input::held_as_user_page(&page).await {' \
   '    if page.preview || (crate::seat_input::held_as_user_page(&page).await && false) {'
# AJ4 the -still id gives the moving copy (red on still_moves)
it slot_icons.rs '        Some(s) => (s, true),' \
   '        Some(s) => (s, false),'
# AJ5 the icon is kept as it was given (red on kept_as_given)
si '    put_once(&dir.join(format!("{sha}.svg")), c.moving.as_bytes())?;' \
   '    put_once(&dir.join(format!("{sha}.svg")), svg)?;' \
   an_icon_is_kept_as_cleaned_in_two_copies
# AJ6 an icon ai_slots names is pruned (red on pruned_wrong)
si '        .filter(|(_, s)| !held.contains(s))' \
   '        .filter(|(_, s)| !held.contains(s) || true)' \
   the_oldest_icons_go_but_never_one_in_use
# AJ7 order without you first is taken (red on bad_shape_taken)
pp '    if order.first().and_then(Value::as_str) != Some("you") {' \
   '    if order.first().and_then(Value::as_str) != Some("you") && false {'
# AJ8 a home in a slot not there is taken (red on bad_shape_taken)
pp '        if !short || !slot.as_str().is_some_and(|x| ids.contains(x)) {' \
   '        if !short || !slot.as_str().is_some_and(|x| ids.contains(x) || !x.is_empty()) {'
# AJ9 a 13th slot is taken (red on bad_shape_taken)
pp '    if slots.len() > SLOTS_MAX {' \
   '    if slots.len() > SLOTS_MAX + 1 {'
# AJ10 a name counted in bytes (red on good_refused: 8 characters of 3 bytes)
pp '            (1..=SLOT_NAME_MAX).contains(&n.chars().count()) && !n.chars().any(char::is_control)' \
   '            (1..=SLOT_NAME_MAX).contains(&n.len()) && !n.chars().any(char::is_control)'
# AJ11 (9ad07 12-16 (2)) a kept icon file not aibd's is written over (red on broken_overwritten)
si '            if m.is_file() && std::fs::read(p)? == bytes {' \
   '            if m.is_file() && (std::fs::read(p)? == bytes || true) {' \
   an_icon_is_kept_as_cleaned_in_two_copies
