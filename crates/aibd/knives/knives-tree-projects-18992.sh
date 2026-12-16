#!/usr/bin/env bash
# aib-knives: os=unix   # the e2e uses the seat-input harness (cfg(unix)); the lib tests run anywhere
# PA1–PA6 (9ad07 12-16, Andy 「還有什麼沒修的全修」, the projects page): each top item of
# GET /api/v1/tree says `seats_ever` ([{seat, at}], newest first) and `last_open_at`: the seats the
# tree names on it or under it and the seats assigned there, at when each last began a session
# (an assignment newer than that is its at). Run from the repo root; -eo pipefail like GitHub's
# `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
unit() { python3 -I scripts/knife.py crates/aibd/src/project_seen.rs "$1" "$2" \
  --expect-fail "project_seen::tests::$3" \
  -- cargo test -p aibd --locked --lib "project_seen::tests::$3"; }
# PA1 a seat named under a top item counts for that inner item only (red on deep_seats_not_on_top)
unit 'on.entry((tops.top(id), s.seat_id.as_str())).or_insert(None);' \
  'on.entry((id.to_owned(), s.seat_id.as_str())).or_insert(None);' \
  the_seats_an_items_tree_names_are_its_top_items
# PA2 an assignment newer than the last session is not its at (red on assignment_not_counted)
unit 'let at = assigned_at.map_or(worked, |a| a.max(worked));' \
  'let at = assigned_at.map_or(worked, |a| a.min(worked));' \
  an_assignment_puts_its_seat_on_the_top_item
# PA3 an inner item gets the keys too (red on inner_item_has_keys)
unit 'if tops.top(id) != id {' 'if tops.top(id) != id && false {' only_top_items_get_the_keys
# PA4 four hex characters are taken for a code
unit "if c.len() == 5 && c.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {" \
  "if c.len() == 5 || c.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {" \
  only_seat_codes_are_read_from_an_item
# PA5 the last session is not read: a seat reads when it was made
unit 'let worked = s.last_start.as_deref().unwrap_or(s.created_at.as_str());' \
  'let worked = s.last_start.as_deref().filter(|_| false).unwrap_or(s.created_at.as_str());' \
  the_seats_an_items_tree_names_are_its_top_items
# PA6 the tree read does not put them on (red on the real aibd)
python3 -I scripts/knife.py crates/aibd/src/workspace.rs 'crate::project_seen::add_to(v, &t, &seen);' \
  'crate::project_seen::add_to(&mut v[..0], &t, &seen);' \
  --expect-fail each_top_item_says_its_seats_and_when_one_last_worked \
  -- cargo test -p aibd --locked --test tree_projects each_top_item_says_its_seats_and_when_one_last_worked
