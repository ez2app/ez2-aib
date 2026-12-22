#!/usr/bin/env bash
# aib-knives: os=unix
# crate::seat_brief: a seat is told its brain's newest notes when it starts (security review pending)
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# sbf-open (a seat is told nothing when it opens)
python3 -I scripts/knife.py crates/aibd/src/seats.rs \
  '                    route: req.brain_route.as_deref(),' \
  '                    route: None,' \
  --expect-fail a_seat_is_told_its_brains_newest_notes_when_it_starts \
  -- cargo test -p aibd --locked --test seat_brief_open a_seat_is_told_its_brains_newest_notes_when_it_starts
# sbf-again (a seat started again is told nothing)
python3 -I scripts/knife.py crates/aibd/src/revive.rs \
  '        route: meta.brain_route.as_deref(),' \
  '        route: None,' \
  --expect-fail a_seat_is_told_its_brains_newest_notes_when_it_starts \
  -- cargo test -p aibd --locked --test seat_brief_open a_seat_is_told_its_brains_newest_notes_when_it_starts
# sbf-codex (told again with every turn of a codex seat)
python3 -I scripts/knife.py crates/aibd/src/sessions.rs \
  '                            brief_heard(&briefs, &seat, h.turn_failed);' \
  '                            brief_heard(&briefs, &seat, true);' \
  --expect-fail a_seat_is_told_its_brains_newest_notes_when_it_starts \
  -- cargo test -p aibd --locked --test seat_brief_open a_seat_is_told_its_brains_newest_notes_when_it_starts
# sbf-failed (a turn that failed counts as heard)
python3 -I scripts/knife.py crates/aibd/src/codex_wire.rs \
  '                h.turn_failed = v["params"]["turn"]["status"] == "failed";' \
  '                h.turn_failed = false;' \
  --expect-fail a_seat_is_told_its_brains_newest_notes_when_it_starts \
  -- cargo test -p aibd --locked --test seat_brief_open a_seat_is_told_its_brains_newest_notes_when_it_starts
# sbf-brand (a seat moved to another brand is told)
python3 -I scripts/knife.py crates/aibd/src/seat_brief.rs \
  '        Ok(Some(k)) if k.brands.iter().any(|b| b == brand) => Ok(k),' \
  '        Ok(Some(k)) if k.brands.iter().any(|b| !b.is_empty()) => Ok(k),' \
  --expect-fail a_seat_is_told_its_brains_newest_notes_when_it_starts \
  -- cargo test -p aibd --locked --test seat_brief_open a_seat_is_told_its_brains_newest_notes_when_it_starts
# sbf-unread (a record that cannot be read lets every brand be told)
python3 -I scripts/knife.py crates/aibd/src/seat_brief.rs \
  '        Ok(b) => serde_json::from_slice(&b).map(Some).map_err(|_| ()),' \
  '        Ok(b) => Ok(serde_json::from_slice(&b).unwrap_or_default()),' \
  --expect-fail a_seat_is_told_its_brains_newest_notes_when_it_starts \
  -- cargo test -p aibd --locked --test seat_brief_open a_seat_is_told_its_brains_newest_notes_when_it_starts
# sbf-back (a note taken back is told)
python3 -I scripts/knife.py crates/aibd/src/seat_brief.rs \
  '                taken_back: r.deleted_at.is_some(),' \
  '                taken_back: false,' \
  --expect-fail a_seat_is_told_its_brains_newest_notes_when_it_starts \
  -- cargo test -p aibd --locked --test seat_brief_open a_seat_is_told_its_brains_newest_notes_when_it_starts
# sbf-secret (a note with a key in it is told)
python3 -I scripts/knife.py crates/aibd/src/seat_brief.rs \
  '                secret: &secret,' \
  '                secret: &|_| false,' \
  --expect-fail a_seat_is_told_its_brains_newest_notes_when_it_starts \
  -- cargo test -p aibd --locked --test seat_brief_open a_seat_is_told_its_brains_newest_notes_when_it_starts
# sbf-off (a seat is told though this computer did not turn it on)
python3 -I scripts/knife.py crates/aibd/src/seat_brief.rs \
  '    let Some(route) = seat.route.filter(|r| on() && !r.is_empty()) else {' \
  '    let Some(route) = seat.route.filter(|r| !r.is_empty()) else {' \
  --expect-fail a_seat_is_told_its_brains_newest_notes_when_it_starts \
  -- cargo test -p aibd --locked --test seat_brief_open a_seat_is_told_its_brains_newest_notes_when_it_starts
# sbf-raised (a seat raised for a time is told)
python3 -I scripts/knife.py crates/aibd/src/seat_brief.rs \
  '    let got = if crate::perm_raise_do::holds(seat.id).is_some() {' \
  '    let got = if crate::perm_raise_do::shut(seat.id) {' \
  --expect-fail a_raised_seat_is_not_told_its_brains_notes_until_it_is_back \
  -- cargo test -p aibd --locked --test seat_brief_raise a_raised_seat_is_not_told_its_brains_notes_until_it_is_back
# sbf-own (a seat reads in its own list what the page is told)
python3 -I scripts/knife.py crates/aibd/src/seat_brain.rs \
  '        o.remove("brain_told");' \
  '' \
  --expect-fail a_raised_seat_is_not_told_its_brains_notes_until_it_is_back \
  -- cargo test -p aibd --locked --test seat_brief_raise a_raised_seat_is_not_told_its_brains_notes_until_it_is_back
# sbf-names (a password under its name is let out)
python3 -I scripts/knife.py crates/aibd/src/note_secret.rs \
  '        || named(r, &t)' \
  '' \
  --expect-fail 'note_secret::tests::what_looks_like_a_password_or_a_key_is_one' \
  -- cargo test -p aibd --locked --lib -- note_secret::
# SBF0 control: a word after a comment changes nothing
cargo run -q --locked -p aib-xtask -- knife-control --name SBF0 \
  --mark crates/aibd/src/seat_brief.rs "/// The newest of them are opened." \
  --named 'seat_brief::tests::only_a_brand_the_record_has_may_be_told' \
  -- cargo test -p aibd --locked --lib -- seat_brief::
