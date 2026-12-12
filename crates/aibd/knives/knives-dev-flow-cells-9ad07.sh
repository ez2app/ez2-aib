#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.1.4, what each cell of a project was walked (做法 r3 乙;
# crates/aibd/src/dev_flow_cells.rs). Each knife breaks one rule and must turn its own test red
# (scripts/knife.py: BITES only when the named test is among the failed); each still builds under
# RUSTFLAGS=-Dwarnings. Run from the repo root. Picked up by the crate-knives job (job rust, the
# default), as knives-dev-flow-misdo-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
ku() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_cells.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_cells::tests::; }
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_cells.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::cells::; }
kd() { python3 -I scripts/knife.py crates/aib-store/src/flow/cells.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::cells::; }

# CLK1 a span is of the last time the cell was gone into, whenever it began
ku '    before.copied().or_else(|| one.then_some(first))' \
   '    before.or(of.last()).copied().or_else(|| one.then_some(first))' \
   a_span_is_of_the_rulebook_the_cell_was_gone_into_under
# CLK2 a span of before every time is lost, with one rulebook too
ku '    before.copied().or_else(|| one.then_some(first))' \
   '    before.copied().or_else(|| (one && first > times.len()).then_some(first))' \
   a_clock_put_back_loses_nothing_with_one_rulebook
# CLK3 what ended of a time that goes on is in the average
ku '            if t.running {' \
   '            if t.running && !t.ended {' \
   a_time_still_going_on_is_not_in_the_average
# CLK4 every time is timed
ku '            } else if t.ended {' \
   '            } else if t.ended || !t.running {' \
   a_time_with_no_length_is_not_timed
# CLK5 one sent back has passed the cell it is in again
kc '        let before = here.map_or(0, |p| p + usize::from(looked));' \
   '        let before = here.map_or(0, |p| p + usize::from(looked || walked.len() > 2));' \
   one_sent_back_has_not_passed
# CLK6 回頭看 is passed when it is come to
kc '        let looked = last.to_cell == LOOKBACK && task_done(db, &task)?;' \
   '        let looked = last.to_cell == LOOKBACK || task_done(db, &task)?;' \
   look_back_is_passed_when_it_was_done
# CLK7 回頭看 is never passed: no step leaves it
kc '        let looked = last.to_cell == LOOKBACK && task_done(db, &task)?;' \
   '        let looked = last.to_cell != LOOKBACK && task_done(db, &task)?;' \
   look_back_is_passed_when_it_was_done
# CLK8 a review that was not its turn is passed
kc '            if was_in(&c.key) || !at_its_turn(&c.kind) {' \
   '            if was_in(&c.key) || !at_its_turn(&c.kind) || c.kind == "review_plan" {' \
   a_review_that_was_not_its_turn_is_skipped
# CLK9 寫做法, done in the claim, is said to be skipped
kc '            if was_in(&c.key) || !at_its_turn(&c.kind) {' \
   '            if was_in(&c.key) || !(at_its_turn(&c.kind) || c.kind == "plan") {' \
   a_review_that_was_not_its_turn_is_skipped
# CLK10 what was walked of a cell taken out of the rulebook is dropped
kc '        if !gone.is_empty() {' \
   '        if gone.len() > latest.len() {' \
   a_review_that_was_not_its_turn_is_skipped
# CLK11 what was walked is put under the rulebook followed now
kc '        all.walk(walked, timed);' \
   '        let now = rb::rulebook_of_item(snap, item).map_or_else(String::new, |(b, _)| b); let moved: Vec<CellStep> = walked.iter().map(|s| CellStep { ruleset: now.clone(), ..(*s).clone() }).collect(); all.walk(&moved.iter().collect::<Vec<_>>(), timed);' \
   what_was_walked_stays_under_its_rulebook
# CLK12 a sending back is counted on the cell the task is sent back to
kc '                all.at(&s.ruleset, &s.from_cell).failed += 1;' \
   '                all.at(&s.ruleset, &s.to_cell).failed += 1;' \
   one_sent_back_has_not_passed
# CLK13 a cell with nothing done has no row
kc '            rows.push(of.remove(&c.key).unwrap_or_default().json(v));' \
   '            rows.extend(of.remove(&c.key).map(|t| t.json(v)));' \
   every_cell_has_a_row
# CLK14 a task put aside is counted among the tasks
kc '    let every = rb::counted_tasks(snap).into_iter().map(|(t, _)| t);' \
   '    let every = rb::counted_tasks(snap).into_iter().map(|(t, _)| t).chain(snap.items.iter().filter(|i| i.name == "Fig").map(|i| i.id.clone()));' \
   every_length_is_there_once
# CLK15 what is of no rulebook is not said
kc '    if all.lost > 0 {' \
   '    if all.lost > items.len() {' \
   every_length_is_there_once
# CLK16 the spans are those of every other project
kd 'WHERE substr(s.run, 1, length(?2)) = ?2 AND i.project = ?1 ORDER BY s.rowid"' \
   'WHERE substr(s.run, 1, length(?2)) = ?2 AND i.project <> ?1 ORDER BY s.rowid"' \
   every_length_is_there_once
