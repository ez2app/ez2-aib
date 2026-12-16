#!/usr/bin/env bash
# aib-knives: os=unix   # the e2e uses the seat-input harness (cfg(unix)); the lib tests run anywhere
# PJ1–PJ19 (9ad07 12-16 A, Andy 「全部專案」): GET /api/v1/projects lists the project cards
# (<home>/projects/*/card.json, aib-project-card/v1) and the AI Dev Flow projects, each with
# `last_open_at` and `seats_ever` ([{seat, code, at}]): a code that is a 2.0 seat's is that seat at
# its newest session start, any other is `seat: null` at the card's work_state.seats[code].at (UTC);
# a card unchanged is not read again. Run from the repo root; -eo pipefail like GitHub's
# `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
unit() { python3 -I scripts/knife.py crates/aibd/src/projects_api.rs "$1" "$2" \
  --expect-fail "projects_api::tests::$3" \
  -- cargo test -p aibd --locked --lib "projects_api::tests::$3"; }
e2e() { python3 -I scripts/knife.py crates/aibd/src/projects_api.rs "$1" "$2" \
  --expect-fail every_card_is_listed_with_its_seats_and_when_one_last_worked \
  -- cargo test -p aibd --locked --test projects_api every_card_is_listed_with_its_seats_and_when_one_last_worked; }
# PJ1 an offset is added the wrong way (-04:00 read as +04:00)
unit 'Some(base - sign * off)' 'Some(base + sign * off)' a_time_with_an_offset_is_turned_to_utc
# PJ2 `role@code` owners are not read
unit "let s = s.rsplit('@').next().unwrap_or(s);" \
  "let s = if false { s.rsplit('@').next().unwrap_or(s) } else { s };" \
  a_code_is_found_bare_after_a_role_or_in_a_seat_id
# PJ3 a code that is a 2.0 seat's is not that seat (red on the real aibd: card_seats)
e2e '.filter(|s| s.seat_id.get(5..10) == Some(code.as_str()));' \
  '.filter(|s| s.seat_id.get(5..10) == Some(code.as_str()) && false);'
# PJ4 a 2.0 seat whose project_uid is the card's is not listed
unit 's.project_uid.as_deref() == Some(card.uid.as_str())' \
  's.project_uid.as_deref() == Some(card.uid.as_str()) && false' \
  a_code_of_a_seat_now_is_that_seat_and_any_other_is_null
# PJ5 (39ac5 / 9ad07 L1) the card's file time counts as opened (red on card_never_opened)
e2e 'let last = ever.iter().filter_map(|e| e.2).max();' 'let last = ever.iter().filter_map(|e| e.2).chain(card.mtime).max();'
# PJ6 a card whose folder is gone stays listed (red on gone_card_listed)
e2e 'kept.cards.retain(|k, _| seen.contains(k));' 'kept.cards.retain(|k, _| seen.contains(k) || true);'
# PJ7 a card of another schema is read as a v1 card
unit 'if v.get("schema").and_then(Value::as_str) != Some(CARD_SCHEMA) {' \
  'if v.get("schema").and_then(Value::as_str) != Some(CARD_SCHEMA) && false {' \
  a_card_names_each_seat_once_and_its_times
# PJ8 the oldest first, one never opened first
unit '            .cmp(&key(a))' '            .cmp(&key(a)).reverse()' the_newest_comes_first_and_one_never_opened_last
# PJ9 a handoff's time is not read
unit 'let handoff_at = s("/layers/handoff/generated_at").and_then(unix_of_any);' \
  'let handoff_at = s("/layers/handoff/generated_at").and_then(unix_of_any).filter(|_| false);' \
  a_card_names_each_seat_once_and_its_times
# PJ10 every card is parsed on every read (red on unchanged_card_read_again)
e2e 'if kept.cards.get(&name).is_some_and(|(s, _)| *s == st) {' \
  'if kept.cards.get(&name).is_some_and(|(s, _)| *s == st) && false {'
# PJ11–PJ15 (9ad07 12-16): a seat opened with project_uid is kept as that project's
seat() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail every_card_is_listed_with_its_seats_and_when_one_last_worked \
  -- cargo test -p aibd --locked --test projects_api every_card_is_listed_with_its_seats_and_when_one_last_worked; }
# PJ11 the project is not written into seat_meta (red on project_seat_not_listed)
seat 'project_uid: req.project_uid.clone(),' 'project_uid: req.project_uid.clone().filter(|_| false),'
# PJ12 a project that is not there opens (red on unknown_project_opened)
seat 'let known = move || crate::projects_api::known(home.as_deref(), &p);' \
  'let known = move || crate::projects_api::known(home.as_deref(), &p) || true;'
# PJ13 the page's project_uid is dropped (red on project_seat_not_listed)
seat 'project_uid: req.project_uid,' 'project_uid: req.project_uid.filter(|_| false),'
# PJ14 a uid of any shape is looked up (red: reason project_unknown, not project_uid)
seat '        .is_some_and(|p| !crate::projects_api::uid_shape(p))' \
  '        .is_some_and(|p| !crate::projects_api::uid_shape(p) && false)'
# PJ15 an empty uid has the shape
unit '(1..=128).contains(&p.len())' '(0..=128).contains(&p.len())' a_project_uid_is_a_short_plain_word
# PJ16–PJ17 (39ac5 12-16 walk on 062f19bbe): a 2.0 seat opened from a dev-flow project is listed there
# PJ16 seat_meta.project_uid is not read for a dev-flow project (red on opened_seat_not_listed)
unit '.filter(|s| s.project_uid.as_deref() == Some(id.as_str()))' \
  '.filter(|s| s.project_uid.as_deref() == Some(id.as_str()) && false)' \
  a_dev_flow_project_keeps_its_fields_and_says_when_it_last_moved
# PJ17 a seat its tickets name too keeps the older time (red on opened_seat_not_listed)
unit 'Some(e) => e.2 = e.2.max(s.last_start),' 'Some(e) => e.2 = e.2.min(s.last_start),' \
  a_dev_flow_project_keeps_its_fields_and_says_when_it_last_moved
# PJ18 (9ad07 12-16) the same on the real aibd: a seat opened from a dev-flow project (red on dev_flow_seat_not_listed)
e2e '.filter(|s| s.project_uid.as_deref() == Some(id.as_str()))' \
  '.filter(|s| s.project_uid.as_deref() == Some(id.as_str()) && false)'
# PJ19 (39ac5 / 9ad07 L1) the card's file time is not said apart (red on card_file_time)
e2e 'v["card_mtime"] = json!(at(card.mtime));' 'v["card_mtime"] = json!(at(card.mtime.filter(|_| false)));'
