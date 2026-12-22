#!/usr/bin/env bash
# aib-knives: os=unix
# crate::seat_brain: the person's list says which second brain a seat is really bound to (security review pending)
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# sbr-route (a brain with no title is shown by its route key)
python3 -I scripts/knife.py crates/aibd/src/seat_brain.rs \
  '                let name = Some(e.name.clone()).filter(|n| n != route && !n.is_empty());' \
  '                let name = Some(e.name.clone()).filter(|n| !n.is_empty());' \
  --expect-fail 'seat_brain::tests::a_bound_brain_is_shown_by_uid_and_title_never_its_route' \
  -- cargo test -p aibd --locked --lib 'seat_brain::tests::a_bound_brain_is_shown_by_uid_and_title_never_its_route'
# sbr-unread (archives that cannot be read are told as not archived)
python3 -I scripts/knife.py crates/aibd/src/seat_brain.rs \
  '                let why = if archived.is_none() {' \
  '                let why = if archived.is_none() && route.is_empty() {' \
  --expect-fail 'seat_brain::tests::an_archived_or_unread_brain_is_said' \
  -- cargo test -p aibd --locked --lib 'seat_brain::tests::an_archived_or_unread_brain_is_said'
# sbr-list (the list does not say it: the page shows the persona's usual brain again)
python3 -I scripts/knife.py crates/aibd/src/seat_brain.rs \
  '            (Some(r), Some(b)) => b.bound(r),' \
  '            (Some(_), Some(_)) => Value::Null,' \
  --expect-fail 'library_brains_are_listed_preselected_by_the_1x_card_and_bound_at_open' \
  -- cargo test -p aibd --locked --test brain_library 'library_brains_are_listed_preselected_by_the_1x_card_and_bound_at_open'
# SBR0 control: a word after a comment changes nothing
cargo run -q --locked -p aib-xtask -- knife-control --name SBR0 \
  --mark crates/aibd/src/seat_brain.rs "/// What is known of the brains now, read once for a whole list." \
  --named 'seat_brain::tests::a_bound_brain_is_shown_by_uid_and_title_never_its_route' \
  --named 'seat_brain::tests::an_archived_or_unread_brain_is_said' \
  -- cargo test -p aibd --locked --lib -- seat_brain::
