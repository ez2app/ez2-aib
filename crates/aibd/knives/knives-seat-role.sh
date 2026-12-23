#!/usr/bin/env bash
# aib-knives: os=unix
# crate::seat_role: the role a person picks is kept and told at every start, and gives nothing (security review pending)
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# sro-kept (the role is taken and not kept)
python3 -I scripts/knife.py crates/aibd/src/seats.rs \
  '        role: req.role.clone(),' \
  '        role: None,' \
  --expect-fail 'every_brand_is_told_the_role_its_person_picked_and_gets_nothing_by_it' \
  -- cargo test -p aibd --locked --test seat_role_told 'every_brand_is_told_the_role_its_person_picked_and_gets_nothing_by_it'
# sro-again (a seat started again is not told it)
python3 -I scripts/knife.py crates/aibd/src/revive.rs \
  '    let role = crate::seat_role::of_seat(st, &seat.seat_id, meta.role.as_deref()).await;' \
  '    let role = crate::seat_role::of_seat(st, &seat.seat_id, None).await;' \
  --expect-fail 'every_brand_is_told_the_role_its_person_picked_and_gets_nothing_by_it' \
  -- cargo test -p aibd --locked --test seat_role_told 'every_brand_is_told_the_role_its_person_picked_and_gets_nothing_by_it'
# sro-brand (one way of telling leaves it out)
python3 -I scripts/knife.py crates/aibd/src/seats.rs \
  '    if let Some(c) = crate::seat_pack::chosen(role, card) {' \
  '    if let Some(c) = crate::seat_pack::chosen(role.and(None), card) {' \
  --expect-fail 'seat_pack::tests::a_role_is_told_between_the_mode_and_the_card' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::a_role_is_told_between_the_mode_and_the_card'
# sro-order (the persona is said to win over it)
python3 -I scripts/knife.py crates/aibd/src/seat_pack.rs \
  '            "前面的贏後面的：權限 → 角色 → 人格。\n\' \
  '            "前面的贏後面的：權限 → 人格 → 角色。\n\' \
  --expect-fail 'seat_pack::tests::a_role_is_told_between_the_mode_and_the_card' \
  -- cargo test -p aibd --locked --lib 'seat_pack::tests::a_role_is_told_between_the_mode_and_the_card'
# sro-unknown (a uid nobody knows opens a seat, unsaid)
python3 -I scripts/knife.py crates/aibd/src/seats.rs \
  '            Ok(Err(crate::seat_role::Unknown::NotListed)) => {' \
  '            Ok(Err(crate::seat_role::Unknown::NotListed)) if req.persona_uid.is_empty() => {' \
  --expect-fail 'every_brand_is_told_the_role_its_person_picked_and_gets_nothing_by_it' \
  -- cargo test -p aibd --locked --test seat_role_told 'every_brand_is_told_the_role_its_person_picked_and_gets_nothing_by_it'
# sro-mark (what the owner typed may look like a mark of aibd)
python3 -I scripts/knife.py crates/aibd/src/seat_role.rs \
  '    crate::seat_pack::without_marks(s.trim())' \
  '    s.trim().to_owned()' \
  --expect-fail 'seat_role::tests::a_role_the_owner_added_is_one_line_and_no_mark' \
  -- cargo test -p aibd --locked --lib 'seat_role::tests::a_role_the_owner_added_is_one_line_and_no_mark'
# sro-stops (a role not known now keeps the seat from its words, unsaid to the page)
python3 -I scripts/knife.py crates/aibd/src/seat_role.rs \
  '        Err(e) => (None, Some(e.as_str())),' \
  '        Err(_) => (None, None),' \
  --expect-fail 'seat_role::tests::a_page_is_told_which_role_and_what_is_not_known' \
  -- cargo test -p aibd --locked --lib 'seat_role::tests::a_page_is_told_which_role_and_what_is_not_known'
# sro-own-list (a seat is told the role of others)
python3 -I scripts/knife.py crates/aibd/src/seat_brain.rs \
  '        o.remove("role");' \
  '        o.remove("role_");' \
  --expect-fail 'every_brand_is_told_the_role_its_person_picked_and_gets_nothing_by_it' \
  -- cargo test -p aibd --locked --test seat_role_told 'every_brand_is_told_the_role_its_person_picked_and_gets_nothing_by_it'
# SRO0 control: a word after a comment changes nothing
cargo run -q --locked -p aib-xtask -- knife-control --name SRO0 \
  --mark crates/aibd/src/seat_role.rs "/// Why a role is not told." \
  --named 'seat_role::tests::a_role_the_owner_added_is_one_line_and_no_mark' \
  -- cargo test -p aibd --locked --lib -- seat_role::
