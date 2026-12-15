#!/usr/bin/env bash
# aib-knives: os=unix
# RA1–RA11 (9ad07 DESIGN-r40-pick-recent-9ad07-1216, Andy 12-16 「最近開過」): GET /api/v1/personas
# says each persona's last_open_at (the newest start of a session with a process of its seats);
# the pick pages' pins are kept by aibd (prefs pins_ai / pins_project), set by the built-in page
# in this pairing only (afb95). Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
st() { python3 -I scripts/knife.py crates/aib-store/src/seat_meta.rs "$1" "$2" \
  --expect-fail a_personas_last_open_is_its_seats_newest_started_session \
  -- cargo test -p aib-store --locked --test seat_meta a_personas_last_open_is_its_seats_newest_started_session; }
pp() { python3 -I scripts/knife.py crates/aibd/src/page_prefs.rs "$1" "$2" \
  --expect-fail "page_prefs::tests::$3" \
  -- cargo test -p aibd --locked --lib "page_prefs::tests::$3"; }
it() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
  --expect-fail the_pins_are_kept_by_aibd_and_set_by_the_built_in_page_only \
  -- cargo test -p aibd --locked --test page_prefs the_pins_are_kept_by_aibd_and_set_by_the_built_in_page_only; }
# RA1 a spawn that failed (pid 0) counts as an open (red on not_the_newest_or_a_failed_spawn_counted)
st '     WHERE m.persona_uid IS NOT NULL AND x.pid > 0' \
   '     WHERE m.persona_uid IS NOT NULL AND x.pid >= 0'
# RA2 the oldest start, not the newest (red on not_the_newest_or_a_failed_spawn_counted)
st 'const LAST_OPEN: &str = "SELECT m.persona_uid, MAX(x.started_at) FROM seat_meta m' \
   'const LAST_OPEN: &str = "SELECT m.persona_uid, MIN(x.started_at) FROM seat_meta m'
# RA3 a persona never opened is given another's time (red on never_opened_dated)
python3 -I scripts/knife.py crates/aibd/src/workspace.rs \
  '            .and_then(|u| last.get(u))' \
  '            .and_then(|u| last.get(u).or_else(|| last.values().next()))' \
  --expect-fail workspace::tests::each_persona_says_its_own_last_open \
  -- cargo test -p aibd --locked --lib workspace::tests::each_persona_says_its_own_last_open
# RA4 a user folder page sets the pins (red on user_page_sets)
it '                if page.carried || held_as_user_page(&page).await {' \
   '                if page.carried || (held_as_user_page(&page).await && false) {'
# RA5 a carried pairing sets the pins (red on carried_sets)
it '                if page.carried || held_as_user_page(&page).await {' \
   '                if (page.carried && false) || held_as_user_page(&page).await {'
# RA6 the pins go to the contacts preference (red on page_refused)
it '            if page_pref {' \
   '            if page_pref && false {'
# RA7 a stale revision is written (red on stale_written)
pp '    if now != expected {' \
   '    if now != expected && false {' \
   the_pins_are_kept_in_order_by_revision_and_a_broken_file_is_left
# RA8 a later aibd's setting is lost on a write (red on later_name_lost)
pp '    let mut doc = load(&path)?;' \
   '    let mut doc = load(&path).map(|d| Doc { prefs: BTreeMap::new(), ..d })?;' \
   the_pins_are_kept_in_order_by_revision_and_a_broken_file_is_left
# RA9 the file is readable by others (red on readable_by_others)
pp '    crate::platform::write_private_file(&path, &bytes).map_err(BookError::Io)?;' \
   '    std::fs::write(&path, &bytes).map_err(BookError::Io)?;' \
   the_pins_are_kept_in_order_by_revision_and_a_broken_file_is_left
# RA10 a pin listed twice is taken (red on taken)
pp '        if !seen.insert(id) {' \
   '        if !seen.insert(id) && false {' \
   a_pin_list_is_ids_each_once
# RA11 (afb95 REVIEW-batch-1216 2②) the gate names the pins, not every name page_prefs keeps (red on gate_not_by_names)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '                .is_some_and(|n| crate::page_prefs::NAMES.contains(&n));' \
  '                .is_some_and(|n| n.starts_with("pins_") && crate::page_prefs::NAMES.contains(&n));' \
  --expect-fail page_prefs::tests::every_name_kept_here_is_set_by_the_built_in_page_only \
  -- cargo test -p aibd --locked --lib page_prefs::tests::every_name_kept_here_is_set_by_the_built_in_page_only
