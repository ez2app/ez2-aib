#!/usr/bin/env bash
# aib-knives: os=unix
# MS: seats bound to a merged brain go to the kept one at their next open, and back with the undo
# (crates/aibd/src/merge_seats.rs); a brain chosen since is never written over. Each rule, broken,
# turns its own test red.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
OWNER=seats_follow_a_merged_brain_at_their_next_open_and_go_back_with_the_undo
mo() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$OWNER" \
        -- cargo test -p aibd --locked --test merge_seats_owner "$OWNER"; }
mu() { python3 -I scripts/knife.py crates/aibd/src/merge_seats.rs "$1" "$2" --expect-fail "merge_seats::tests::$3" \
        -- cargo test -p aibd --locked --lib "merge_seats::tests::$3"; }
# MS0 the control: a comment changed, nothing may turn red
cargo run -q --locked -p aib-xtask -- knife-control --name MS0 \
  --mark crates/aibd/src/merge_seats.rs '/// Which half of a seat'"'"'s row a merge set.' \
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
mu '    to.brain_next = Some(old.to_string());' \
   '    to.brain_next = Some(kept.to_string());' \
   undone_after_the_seat_started_on_the_kept_brain_it_goes_back_at_its_next_open
# MS5 a switch by hand counts as the merge's
mu '        Ok(_) => return left_alone(state),' \
   '        Ok(_) => {}' \
   a_brain_chosen_since_is_never_written_over
# MS6 a waiting switch set by hand counts as the merge's
mu '        && (row.batch_id == batch_id || kind_is(db, &row.batch_id, other_kind))' \
   '        && (row.batch_id == batch_id || !other_kind.is_empty())' \
   a_brain_chosen_since_is_never_written_over
# MS7 a persona merge set on the same seat since blocks the undo
mu '        && (row.batch_id == batch_id || kind_is(db, &row.batch_id, other_kind))' \
   '        && (row.batch_id == batch_id || kind_is(db, &row.batch_id, "none"))' \
   a_persona_merge_and_a_brain_merge_on_one_seat_are_undone_apart
# MS8 a row changed between the read and the write is written over
python3 -I scripts/knife.py crates/aib-store/src/registry_archive.rs \
  '            if now != was {' \
  '            if now.is_none() && was.is_some() {' \
  --expect-fail merge_seats::tests::the_row_is_changed_only_when_it_is_still_the_one_read \
  -- cargo test -p aibd --locked --lib merge_seats::tests::the_row_is_changed_only_when_it_is_still_the_one_read
