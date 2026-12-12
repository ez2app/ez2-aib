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
kc '            } else if !nothing && (was_in(&c.key) || !at_its_turn(&c.kind)) {' \
   '            } else if !nothing && (was_in(&c.key) || !at_its_turn(&c.kind) || c.kind == "review_plan") {' \
   a_review_that_was_not_its_turn_is_skipped
# CLK9 寫做法, done in the claim, is said to be skipped
kc '            } else if !nothing && (was_in(&c.key) || !at_its_turn(&c.kind)) {' \
   '            } else if !nothing && (was_in(&c.key) || !(at_its_turn(&c.kind) || c.kind == "plan")) {' \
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
kc '                self.at(&into.ruleset, &s.from_cell).failed += 1;' \
   '                self.at(&into.ruleset, &s.to_cell).failed += 1;' \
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

# CLK30 a step back on a ticket that passed is a sending back (18992 M1)
kd "CASE WHEN c.verdict = 'fail' OR b.id IS NOT NULL THEN s.ticket END" \
   "CASE WHEN c.verdict IS NOT NULL OR b.id IS NOT NULL THEN s.ticket END" \
   a_backfill_is_no_sending_back
# CLK31 it failed under the rulebook the task goes on by (18992 L1)
kc '                self.at(&into.ruleset, &s.from_cell).failed += 1;' \
   '                self.at(if n > 0 { &s.ruleset } else { &into.ruleset }, &s.from_cell).failed += 1;' \
   it_failed_under_the_rulebook_it_stood_in
# CLK32 one ticket is counted at each step made on it
ku '            if s.no.as_deref().is_some_and(|t| seen.insert(t)) {' \
   '            if s.no.as_deref().is_some_and(|t| seen.insert(t) || n > 0) {' \
   only_a_ticket_that_says_no_sends_back

# ---- the page (dev-flow-rules.js, dev-flow.js, dev-flow-shell.js; ws-static.test.cjs rules_*) ----
kr() { python3 -I scripts/knife.py apps/web/dist/dev-flow-rules.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
km() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kv() { python3 -I scripts/knife.py apps/web/dist/dev-flow-shell.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# CLK17 it is read while every block is folded
kr 'd.rules.some((k) => NEED.includes(k));' 'd.rules.length >= 0;'
# CLK18 each block that is opened reads it again
kr 'if (!was || d.fresh) load();' 'load();'
# CLK19 the average is over every time, not the ones with a length
kr 'window.dfHelp.dur(num(c[k]) / num(c.timed))' 'window.dfHelp.dur(num(c[k]) / num(c.times))'
# CLK20 what could not be read leaves the numbers read before
kr 'S.got = b; S.bad = !b;' 'S.got = b || S.got; S.bad = !b;'
# CLK21 another project's late answer is drawn
kr '      if (S.id !== id) return; // 讀的時候換了專案' '      if (!S.id) return;'
# CLK22 a rulebook this project does not use says it has real records
kr '(bookOf(v.id) ? W.s_real : W.unused)' '(bookOf(v.id) ? W.s_real : W.s_real)'
# CLK23 the review's own block is there for every cell
kr "parentNode.hidden = !(v && v.at && v.at.review);" "parentNode.hidden = !(v && v.at);"
# CLK24 a cell pressed opens nothing
kv 'for (const k of arr(d.keys)) if (!S.open[k]) setFold(k, true);' 'for (const k of arr(d.keys)) if (S.open[k]) setFold(k, true);'
# CLK25 what opened by itself is remembered as if the person had
kv 'for (const k of arr(d.keys)) if (!S.open[k]) setFold(k, true);' 'for (const k of arr(d.keys)) if (!S.open[k]) { S.mine[k] = true; setFold(k, true); }'
# CLK26 the person is not led to the block
kv "if (f) { f.scrollIntoView({ block: 'start' });" "if (f && !d.go) { f.scrollIntoView({ block: 'start' });"
# CLK27 a review takes a number of the flow
km 'if (!rbReview(c)) no += 1;' 'no += 1;'
# CLK28 what is being typed is lost when the same version is read again
km "if (RB.seen !== RB.id + ':' + rbBase()) rbNewer();" 'if (RB.seen) rbNewer();'
# CLK29 what the AI reads is read while folded
km 'if (RB.wordOpen && k && RB.v && RB.preview[k] === undefined)' 'if (k && RB.v && RB.preview[k] === undefined)'
# CLK33 the cell being typed in, pressed again, loses what was typed
km 'if (key !== RB.open) { rbKeep(); RB.open = key; }' 'RB.edit = null; RB.open = key;'
# CLK34 another cell looked at, what was typed in the first is gone
km 'if (RB.edit) RB.kept[RB.open] = RB.edit; RB.edit = null;' 'RB.edit = null;'
# CLK35 what was typed is dropped with nothing said
km 'if (lost) rbSay(W.rb_lost);' 'if (lost) rbSay(W.rb_back);'
# CLK36 it says so with nothing typed
km 'const kept = {}; let lost = false;' 'const kept = {}; let lost = true;'
# CLK37 one press reads the words twice
km 'if (!openId || RB.reading[one]) return;' 'if (!openId) return;'
# CLK38 words of the version before are shown for this one
km 'if (now() !== at) return;' 'if (!at) return;'
# CLK39 one cell saved, what was typed in another is dropped
km 'if (mine || (c && was === E.was)) {' 'if (mine) {'
# CLK43 what was typed in a deleted kind goes to the cell of the same name
km 'rbTurn(RB_DEFAULT);' 'RB.id = RB_DEFAULT;'
# CLK40 typed after the save was sent: taken as saved
km 'E.was = E.at;' 'E.was = rbNow(E);'
# CLK41 and what was typed is kept over a cell another changed
km 'if (mine || (c && was === E.was)) {' 'if (c) {'
# CLK42 read at last, the keyboard is left nowhere
kr 'if (h) h.focus({ preventScroll: true });' 'if (!h) d.focus();'
