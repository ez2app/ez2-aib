#!/usr/bin/env bash
# aib-knives: os=unix
# MS: seats bound to a merged brain go to the kept one at their next open, and back with the undo
# (crates/aibd/src/merge_seats.rs); a brain chosen since is never written over. Each rule, broken,
# turns its own test red.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
mo() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail seats_follow_a_merged_brain_at_their_next_open_and_go_back_with_the_undo \
        -- cargo test -p aibd --locked --test merge_seats_owner seats_follow_a_merged_brain_at_their_next_open_and_go_back_with_the_undo; }
mu() { python3 -I scripts/knife.py crates/aibd/src/merge_seats.rs "$1" "$2" --expect-fail "merge_seats::tests::$3" \
        -- cargo test -p aibd --locked --lib "merge_seats::tests::$3"; }
# MS0 the control: a comment changed, nothing may turn red
cargo run -q --locked -p aib-xtask -- knife-control --name MS0 \
  --mark crates/aibd/src/merge_seats.rs '/// Which half of a seat'"'"'s record a switch changed.' \
  --run 'test merge_seats::tests::a_brain_chosen_since_is_never_written_over=1' --tail aibd \
  -- cargo test -p aibd --locked --lib merge_seats::tests::a_brain_chosen_since_is_never_written_over
# MS1 the merge leaves its seats on the merged brain
mo crates/aibd/src/merge_acts.rs \
  '            seats_follow(j, g, keep, at)?;' \
  '            let _ = (&seats_follow, &at);'
# MS2 a seat bound to another brain since the preview is switched all the same
mo crates/aibd/src/merge_acts.rs \
  '            merge_seats::next_route(row.as_ref(), m).is_some_and(|r| routes.contains(&r))' \
  '            merge_seats::next_route(row.as_ref(), m).is_some_and(|r| routes.contains(&r) || !r.is_empty())'
# MS3 a bot seat is set to switch at a start it never has
mu '            if crate::bot::caps::is_bot(&m.provider) {' \
   '            if m.provider.is_empty() {' \
   a_seat_follows_by_what_it_opens_with_next_and_a_bot_seat_is_named_apart
# MS4 the undo of a seat that started on the kept brain leaves it there
mu '    to.brain_next = (on != Some(old)).then(|| old.to_string());' \
   '    to.brain_next = (on != Some(old)).then(|| kept.to_string());' \
   undone_after_the_seat_started_on_the_kept_brain_it_goes_back_at_its_next_open
# MS5 a brain chosen by hand counts as the merge's
mu '    if now != kept || standing(db, by, seat).as_deref() != Some(step.batch_id.as_str()) {' \
   '    if now != kept {' \
   a_brain_chosen_since_is_never_written_over
# MS6 a brain taken at one start with a persona is not known as the merge's
mu '        .find(|b| made(db, b, seat).is_some_and(|m| !m.undone && m.kept == now)))' \
   '        .find(|b| made(db, b, seat).is_some_and(|m| m.undone && m.kept == now)))' \
   a_persona_merge_and_a_brain_merge_on_one_seat_are_undone_apart
# MS7 a brain merge set on the same seat since blocks the undo of the persona
mu '        && (row.batch_id == batch_id || kind_is(db, &row.batch_id, "brain"))' \
   '        && (row.batch_id == batch_id || kind_is(db, &row.batch_id, "none"))' \
   a_persona_merge_and_a_brain_merge_on_one_seat_are_undone_apart
# MS8 a row changed between the read and the write is written over
python3 -I scripts/knife.py crates/aib-store/src/registry_archive.rs \
  '            if now != was {' \
  '            if now.is_none() && was.is_some() {' \
  --expect-fail merge_seats::tests::the_row_is_changed_only_when_it_is_still_the_one_read \
  -- cargo test -p aibd --locked --lib merge_seats::tests::the_row_is_changed_only_when_it_is_still_the_one_read
# MS9 the later merge's undo goes back to the brain of an earlier one already undone
mo crates/aibd/src/merge_seats.rs \
  '        let earlier = from_of(&b).filter(|f| undo_tried(db, f));' \
  '        let earlier = from_of(&b).filter(|f| f.is_empty() && undo_tried(db, f));'
# MS10 what a later merge's undo put back counts as chosen by a person
mo crates/aibd/src/merge_seats.rs \
  '        let m = made(db, &id, seat)?;' \
  '        let m = made(db, &id, seat).filter(|m| !m.undone)?;'
# MS11 a seat a later merge took on is said to be changed by a person
mo crates/aibd/src/merge_seats.rs \
  '    if taken_on(db, by.clone(), &step.batch_id, seat) {' \
  '    if taken_on(db, by.clone(), "none", seat) {'
# MS12 an undo ended before its mark says so too the second time
mu '    if now == old {' \
   '    if now == old && on == Some(old) {' \
   an_undo_ended_before_its_mark_is_done_again_and_says_the_same
# MS13 a merge undone while a later one held the seat still counts as the one that holds it
mu '        if !m.undone && !undo_tried(db, &id) {' \
   '        if !m.undone {' \
   merges_one_into_the_next_undone_in_any_order_put_the_seat_back_on_its_first_brain
