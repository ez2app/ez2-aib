#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.4.5 B, whom the flow calls (做法 r5; 18992, aeb5c, afb95): crates/aibd/src/
# dev_flow_now.rs (what a seat is to do), dev_flow_desk.rs (its letters and the now of an
# answer), dev_flow_steps.rs (a head met by a reviewer, the merged marks), crates/aib-store/src/
# flow/calls.rs (the calls' rows). Their tests: src/dev_flow_api/tests/called.rs and beside each.
# Each knife breaks one protection and must turn its own test red (scripts/knife.py: BITES only
# when the named test is among the failed).
# Run from the repo root.
# Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_now::tests::; }
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::; }
kk() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_desk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::; }
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_desk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_desk::tests::; }
kb() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
ky() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::; }
kg() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seats::tests::; }
kb2() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_rulebook.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::; }
kl() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_lookback.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::; }
kf() { python3 -I scripts/knife.py crates/aibd/src/seat_fetch.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_fetch::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seat_fetch::; }
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_read.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::; }
kw() { python3 -I scripts/knife.py crates/aib-store/src/flow/calls.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::; }

# ---- what a seat is to do (dev_flow_now.rs) ----
# DNWK1 the call does not stay on the one it was for
kn '    if let Some(k) = open.iter().find(|k| on.contains(k)).or(open.first()) {' \
   '    if let Some(k) = open.first() {' \
   what_it_is_called_to_stays_while_it_can_be_handed_in
# DNWK2 a new task is claimed while one not handed in waits for somebody
kn '    if let Some(w) = held(true) {' '    if let Some(w) = held(true).filter(|_| false) {' \
   a_task_that_waits_before_its_hand_in_holds_the_next_claim
# DNWK3 a task in hand does not come first
kn '    if let Some((_, k)) = first(own.collect()) {' \
   '    if let Some((_, k)) = first(own.collect()).filter(|_| mine.len() < 2) {' \
   a_writer_is_called_in_the_order_of_what_it_has_in_hand
# DNWK19 (aeb5c M1) another small item is begun while a done of this seat's is in review
kn '        .filter(|m| m.ask == Ask::Claim { unmet: None } && free(m) && under_review(m).is_none())' \
   '        .filter(|m| m.ask == Ask::Claim { unmet: None } && free(m))' \
   another_small_item_is_not_begun_while_a_done_is_in_review
# DNWK20 (18992 N1) a seat taken off a task it holds is told to add it back, not to be taken off
kn '        let why = if passed_on { Why::TakeOff } else { Why::Aside };' \
   '        let why = if passed_on && on.len() > 9 { Why::TakeOff } else { Why::Aside };' \
   a_claim_that_would_be_refused_is_not_called
# DNWK4 what a task needs is not looked at
kc '                unmet: self.unmet(seat, id)?,' '                unmet: if false { self.unmet(seat, id)? } else { None },' \
   anothers_work_is_there_once_it_is_passed_and_merged
# DNWK5 what the item above needs is not looked at
kc '            if p.active && up.contains(&p.item.as_str()) {' \
   '            if p.active && up.first().is_some_and(|i| *i == p.item) {' \
   what_needs_an_item_with_nothing_to_do_waits_for_the_person
# DNWK6 an item with nothing to do under it is taken as walked
kc '            Some(Waits::Person(Why::Empty))' '            None' \
   what_needs_an_item_with_nothing_to_do_waits_for_the_person
# DNWK7 another seat's work is there before it is merged
kc '        Ok(Some(Waits::Person(why)))' '        Ok(Some(Waits::Person(why)).filter(|_| false))' \
   anothers_work_is_there_once_it_is_passed_and_merged
# DNWK8 (18992) another seat's work nobody reviewed is taken as reviewed: its merge is asked for
kc '        if s.reviewed && !lit {' '        if s.reviewed && !lit && id.is_empty() {' \
   work_that_is_never_merged_here_is_said_so
# DNWK9 合回 lit by the review list alone: nobody is called and the task stays in 審成果
kc '            return Ok((kind == REVIEW && last).then_some(done.id));' \
   '            return Ok((kind == REVIEW && last && false).then_some(done.id));' \
   a_review_lit_by_the_list_alone_does_not_stay_there
# DNWK10 the one who wrote the work is waited for as its reviewer
kc '        if need > 1 {' '        if need > 9 {' \
   who_wrote_the_work_is_not_waited_for_as_its_reviewer
# DNWK11 a head met by a reviewer does not call the writer
kc '        if s.handed && self.head_moved(id, kind, done.as_deref())? {' \
   '        if s.handed && self.head_moved(id, kind, done.as_deref())? && id.is_empty() {' \
   a_head_that_moved_calls_the_writer_and_not_the_reviewers
# DNWK21 (18992 M2, aeb5c M1) passed work is called back by a head seen late
kc '        Ok(head.as_deref() != Some(seen.as_str()) && !settled(self.db, id, kind)?)' \
   '        Ok(head.as_deref() != Some(seen.as_str()) || (false && settled(self.db, id, kind)?))' \
   a_review_that_comes_late_does_not_call_passed_work_back
# DNWK22 (18992 M1) a merge of another task of that seat counts as this one's
kc '        let mut of = self.merged.iter().filter(|m| m.item == id);' \
   '        let mut of = self.merged.iter().filter(|m| !m.item.is_empty() && !id.is_empty());' \
   anothers_work_is_there_once_it_is_passed_and_merged
# DNWK23 (18992 L2) only the seat named to write it still waits for the review of what it wrote
kc '                if wrote.iter().any(|w| w == id) {' \
   '                if wrote.iter().any(|w| w == id) && writes.contains(id) {' \
   the_seat_that_handed_it_in_waits_for_its_review

# bitten by the walk itself (aeb5c M2 e): not called, called to what is refused, never finished
# DNWK24 a task sent back calls nobody
kc '            CODE if s.back => Ask::Back(DO_DONE),' '            CODE if s.back => Ask::Rest,' \
   a_walk_never_leaves_a_seat_with_nothing_to_do_and_work_to_hand_in
# DNWK25 a claim is called while another task is in 寫程式
kc '    let free = |m: &&Mine| !other(m, |o| o.in_code || o.in_plan);' \
   '    let free = |m: &&Mine| !other(m, |o| o.in_plan && o.in_code);' \
   a_walk_never_leaves_a_seat_with_nothing_to_do_and_work_to_hand_in
# DNWK26 the reviewers are not called to a done handed in again
kc '        if done.who == seat || self.head_moved(id, kind, Some(&done.id))? {' \
   '        if done.who == seat || self.db.tickets_of(id)?.iter().filter(|t| t.kind == done.kind).count() > 1 {' \
   a_walk_never_leaves_a_seat_with_nothing_to_do_and_work_to_hand_in

# ---- the letters and the now (dev_flow_desk.rs) ----
# DNWK12 the answer does not say what is to be done now
kk '                body["now"] = now;' '                let _ = now;' \
   a_seats_answer_says_what_it_is_to_do_now
# DNWK13 naming a seat is not followed by a look at the seats
kk '    (crate::dev_flow_graph::LAYOUT_SET, WORDS),' \
   '    (crate::dev_flow_graph::LAYOUT_SET, WORDS), (crate::dev_flow_api::ITEM_ASSIGN, WORDS),' \
   every_act_changes_the_calls_or_says_why_not
# DNWK14 a mode not read takes the calls back, and they are told again once it is
kk '                None => return Ok(None),' '                None => Vec::new(),' \
   a_mode_not_read_takes_no_call_back
# DNWK27 (18992 M3) every call of the turn is taken as said by the answer: the others have no letter
kk '                let how = if told && n == 0 {' \
   '                let how = if told && n < 99 {' \
   what_the_answer_does_not_say_gets_its_letter
# DNWK28 (afb95 L1) a call's letter is made of whatever step is last now
kk '        if last.as_ref().map(|s| &s.id) != k.step.as_ref() {' \
   '        if last.is_none() != k.step.is_none() {' \
   a_letter_waits_for_no_task_that_has_moved_on
# DNWK29 (afb95 L2) a call is not looked at once more before its letter goes
kk '            let Some(row) = self.db.call_on(&due.id)? else {' \
   '            let Some(row) = Some(due.clone()) else {' \
   a_call_taken_back_between_two_letters_is_not_sent
# DNWK30 (afb95 L2) marked sent before it is sent: one that did not go never goes
kk '            match self.call.send_now(seat, &text, &key) {' \
   '            self.db.call_sent(&row.id, &key)?; match self.call.send_now(seat, &text, &key) {' \
   a_call_taken_back_between_two_letters_is_not_sent
# DNWK31 (afb95 L2) the lines of a send-back are told to whoever is called
kk '            back: if writer { self.back_of(&k.item)? } else { None },' \
   '            back: if writer || !k.item.is_empty() { self.back_of(&k.item)? } else { None },' \
   a_reviewers_letter_has_no_lines_of_a_send_back
# DNWK32 (afb95 L2) an id that is not an id goes in a letter
kd '        if !crate::dev_flow_resume::note_shape_ok(&k.item, cell, t) {' \
   '        if !crate::dev_flow_resume::note_shape_ok(&k.item, cell, t) && k.act.is_empty() {' \
   a_letter_carries_ids_and_a_cells_key_only
# DNWK33 (18992 L4) the act stops with the one that asked for it
kd '    let both = tokio::spawn(async move {' \
   '    async fn here<T: Future>(f: T) -> Result<T::Output, tokio::task::JoinError> { Ok(f.await) } let both = here(async move {' \
   an_act_is_followed_when_the_asker_hung_up
# DNWK34 (afb95 a) an act whose asks are collected goes to another task: a window would open
kd '    if crate::owner_ok::is_collecting() {' '    if who.is_empty() && crate::owner_ok::is_collecting() {' \
   an_act_whose_asks_are_collected_stays_on_its_task
# DNWK35 (afb95 f) the acts of one seat pile up
kd '        if *n >= RUNNING_MAX {' '        if *n >= RUNNING_MAX + 9 {' \
   acts_of_one_seat_do_not_pile_up

# ---- a head met, the merged marks (dev_flow_steps.rs) ----
# DNWK15 a reviewer meets another head: not kept, the writer is never called
ks '            self.seen_moved(&done.id, &now, f.now);' '            let _ = &now;' \
   a_head_that_moved_calls_the_writer_and_not_the_reviewers
# DNWK36 (18992, the edge of M2) 合回 lit in 審成果 by the list alone counts as passed for good
ks '    Ok(kind == LOOKBACK && merge_state(db, item, None)?.lit)' \
   '    Ok(!kind.is_empty() && merge_state(db, item, None)?.lit)' \
   lit_but_still_in_review_a_moved_head_calls_the_writer
# DNWK16 (18992) 合回 marks work nobody reviewed as merged, and its 24 hours begin
ks '            if let (false, true, Some(head)) = (there, state.lit, &state.head) {' \
   '            if let (false, true, Some(head)) = (there, state.lit || !t.is_empty(), &state.head) {' \
   anothers_work_is_there_once_it_is_passed_and_merged
# DNWK17 a done handed in again on the same head is not its failing reviewer's to review
ka '        .filter(|(_, pass, this)| *pass || *this)' \
   '        .filter(|(_, pass, this)| *pass || *this || !done.id.is_empty())' \
   a_fail_sends_the_task_back_with_its_lines_and_the_third_time_asks

# ---- the rows (aib-store flow/calls.rs) ----
# DNWK18 a call no longer wanted stays on
kw '        if !want.iter().any(|w| w.key == c.key) {' \
   '        if !want.iter().any(|w| w.key == c.key) && want.len() > 9 {' \
   a_seat_named_again_is_called_again

# ---- the merged mark once (aib-store flow.rs) ----
# DNWK37 (18992 L3) 合回 pressed twice at a time is two marks
kb '                               WHERE item = ?1 AND kind = ?2 AND at >= ?3)",' \
   '                               WHERE item = ?1 AND kind = ?2 AND at > ?3)",' \
   a_mark_kept_once_is_one_row_until_the_next_hand_in

# ---- reviewed by itself, and the review begun with no ticket (做法 r7 §3, r8 §3, r9 §1) ----
# DNWK38 a done another seat waits for is not reviewed before its small item is all handed in
kc $'        if self.waited_for(id)? {\n            return Ok(true);\n        }\n        let Some((by, at))' \
   '        let Some((by, at))' \
   a_task_another_seat_waits_for_is_reviewed_by_itself
# DNWK39 (aeb5c r7 M1) only the one waited for is reviewed, not what its merge may bring
kc '            if handed.is_some_and(|h| claimed < h)' \
   '            if handed.is_some_and(|h| claimed < h && h == 0)' \
   what_the_merge_may_bring_is_reviewed_with_it
# DNWK40 (r9 §1) the next task of the same small item is begun under the early review
kc '        let others = review.iter().filter(|o| o.early || o.unit != m.unit);' \
   '        let others = review.iter().filter(|o| o.unit != m.unit);' \
   what_the_merge_may_bring_is_reviewed_with_it
# DNWK41 the seat that wrote it, waiting for its own work, counts as another
kc '                && self.db.writer(t)?.is_some_and(|w| w != by)' \
   '                && self.db.writer(t)?.is_some_and(|w| w != by || w == by)' \
   nobody_waiting_takes_the_early_review_back
# DNWK42 a need taken off still counts: its last row that was active is read, not its last row (what is
# read holds only those in force, so `p.active` where it is used is asked twice and cuts nothing alone)
ky '                          WHERE q.item = p.item AND q.needs = p.needs)' \
   '                          WHERE q.item = p.item AND q.needs = p.needs AND q.active = 1)' \
   nobody_waiting_takes_the_early_review_back
# DNWK43 handed in while the small item is in 審成果: nobody is called to review it
kc '            if handed == Some(i) && !there.is_empty() {' \
   '            if handed == Some(i) && there.len() > 9 {' \
   the_last_open_task_put_aside_begins_the_review
# DNWK44 the last open task is put aside and the review never begins
ks '        if status == StatusCode::OK && CHANGES_UNIT.contains(&kind) {' \
   '        if status != StatusCode::OK && CHANGES_UNIT.contains(&kind) {' \
   the_last_open_task_put_aside_begins_the_review
# DNWK45 it begins while another task is still to hand in
ks $'            if w.kind.as_deref() != Some(LOOKBACK) || to_be_tested(&self.db, snap, t)? {\n                return Ok(false);' \
   $'            if w.kind.as_deref() != Some(LOOKBACK) || to_be_tested(&self.db, snap, t)? {\n                continue;' \
   the_last_open_task_put_aside_begins_the_review
# DNWK46 a task put aside on the page still counts as one of its small item
kb2 '    let counted = layers.counted(&snap.aside);' \
   '    let counted = layers.counted(&Default::default());' \
   a_task_put_aside_is_no_part_of_the_hand_in
# DNWK47 a small item waits for good for the 驗收 of what is put aside
ky '        if deferred_in(c, &id)?.is_none() {' \
   '        if deferred_in(c, &id)?.is_none() || !id.is_empty() {' \
   a_small_item_is_done_without_what_is_put_aside

# DNWK52 (aeb5c on e031c9f89 M1) 你審 is due while another task is still in 審成果
ks '            kinds.any(|k| rb::after_hand_in(k) && place(k) <= place(&c.kind))' \
   '            kinds.any(|k| k == c.kind && place(k) <= place(&c.kind))' \
   the_persons_review_waits_for_the_seats_review
# DNWK53 (aeb5c on e031c9f89 L2) nothing is looked at when a small item is brought back
ks $'const CHANGES_UNIT: [&str; 4] = [\n    crate::dev_flow_split::ITEM_DEFER,\n    crate::dev_flow_split::ITEM_UNDEFER,' \
   $'const CHANGES_UNIT: [&str; 3] = [\n    crate::dev_flow_split::ITEM_DEFER,' \
   a_small_item_brought_back_goes_to_its_review
# DNWK54 (aeb5c on e031c9f89 L3) a 補審 of what is put aside holds the 驗收
kb2 '    let tasks: Vec<String> = counted_tasks(snap)' \
   '    let tasks: Vec<String> = tasks_of(snap)' \
   a_review_owed_by_what_is_put_aside_holds_no_accept
# DNWK55 what is put aside is asked for no 自查 of its own, and comes back without one
kb2 '            if !t.changed || (rest && !owes) {' \
   '            if !t.changed || rest || owes {' \
   a_review_owed_by_what_is_put_aside_holds_no_accept
# DNWK75 (aeb5c on 2f6c9fa01 L2) nothing is asked of what is put aside once the rest is accepted
kb2 '            if !t.changed || (rest && !owes) {' \
   '            if !t.changed || (rest && (!owes || !t.id.is_empty())) {' \
   what_is_put_aside_owes_its_review_when_the_rest_is_accepted
# DNWK76 (aeb5c on 70a5719a7 L2) 合回 is lit where it can never merge
ks '        if self.call.mergeable(&writer) == Some(false) {' \
   '        if self.call.mergeable(&writer) == Some(false) && item.is_empty() {' \
   work_that_is_never_merged_here_is_said_so
# DNWK77 (做法 r10a 1) the reviewers are not told of what was there before the claim
kk '        Ok(early.map_or(0, |e| e.len()))' \
   '        Ok(early.map_or(0, |e| e.len().min(0)))' \
   what_was_there_before_the_claim_is_shown_to_the_reviewers
# DNWK78 and do not read it
kr '            v["checked"][f] = t.checks[f]["value"].clone();' \
   '            v["checked"][f] = t.checks[f]["none"].clone();' \
   what_was_there_before_the_claim_is_shown_to_the_reviewers
# DNWK79 (aeb5c r10 L2) what was passed without the list counts
ks '        if c.about.as_deref().is_some_and(unshown) {' \
   '        if c.about.as_deref().is_some_and(|id| id.is_empty() && unshown(id)) {' \
   a_done_with_no_list_is_handed_in_again_and_reviewed_again
# DNWK87 (afb95 on 44092c195 L1) whether there was a list is all that is asked
ks '        (Some(want), Some(c)) => !tk::lists_all(&c.checks, want),' \
   '        (Some(_), Some(c)) => !tk::lists_all(&c.checks, &[]),' \
   a_done_whose_list_grew_is_handed_in_and_reviewed_again
# DNWK80 a done with no list cannot be handed in again
ks '            let same = before.is_some() && before == seen.head && listed && !run_since;' \
   '            let same = before.is_some() && before == seen.head && (listed || !writer.is_empty()) && (!run_since || true);' \
   a_done_with_no_list_is_handed_in_again_and_reviewed_again
# DNWK81 (aeb5c r10 L3) what it would bring is said only after it is pressed
ks '            Ok(b) => review["brings"] = b.json(&want.writer),' \
   '            Ok(b) => tracing::debug!(n = b.items.len(), "knife"),' \
   what_merging_would_bring_is_said_before_it_is_pressed
# DNWK56 (aeb5c on e031c9f89 L4) the next task named is one put aside
kl '        if layers.out(t, &aside) || t.id' \
   '        if (layers.out(t, &aside) && t.id.is_empty()) || t.id' \
   a_look_back_names_nothing_put_aside
# DNWK57 what is under an item put aside is not out
ky '             SELECT i.id FROM items i JOIN out ON i.parent = out.id)' \
   "             SELECT i.id FROM items i JOIN out ON i.parent = out.id AND i.id = '')" \
   a_look_back_names_nothing_put_aside

# DNWK48 (做法 r6 §2) the person is told to press a 合回 that never works
kc '        let never = !lit || apart || self.folders.away.contains(&by);' \
   '        let never = !lit || apart || (self.folders.away.contains(&by) && by.is_empty());' \
   work_that_is_never_merged_here_is_said_so
# DNWK49 a seat's folder not read is taken as never merged here
kk '            if self.call.mergeable(&s) == Some(false) {' \
   '            if self.call.mergeable(&s) != Some(true) {' \
   work_that_is_never_merged_here_is_said_so
# DNWK50 the base file not read is the same as none
kg '    (!unread.get()).then_some(into.is_ok())' '    Some(into.is_ok() || (unread.get() && false))' \
   which_seats_work_can_be_merged_is_known_before_it_is_asked_for
# DNWK51 a copy of a registered repository counts as one that merges
kg $'    if crate::repos::is_repo_copy(&author) {\n        return Err(' \
   $'    if crate::repos::is_repo_copy(&author) {\n        return Ok(author);\n    }\n    if false {\n        return Err(' \
   which_seats_work_can_be_merged_is_known_before_it_is_asked_for

# ---- what a seat brings into its own copy (做法 r10) ----
# DNWK58 (§1, afb95 M1) any head of the author's folder is fetched, not the ones the flow gives
kf '    let b = brings.iter().find(|b| b.head == sha).ok_or(No::NotMerged)?;' \
   '    let b = brings.first().ok_or(No::NotMerged)?;' \
   what_passed_comes_in_and_nothing_the_author_did_since
# DNWK59 (§1) a head the author's folder no longer holds is fetched
kf '    if base_holds(&base, hooks, sha).map_err(cannot)?.is_none() {' \
   '    if base_holds(&base, hooks, sha).map_err(cannot)?.is_none() && sha.is_empty() {' \
   a_head_no_longer_there_or_with_no_claim_to_count_from_is_not_fetched
# DNWK60 (afb95 r10 L2) no head at the claim: counted from the fetched one itself, so nothing
kf '    let claim = b.claim.as_deref().ok_or(No::NoClaimHead)?;' \
   '    let claim = b.claim.as_deref().unwrap_or(sha);' \
   a_head_no_longer_there_or_with_no_claim_to_count_from_is_not_fetched
# DNWK61 (§1) a settings file on the way is not looked for
kf '    if names.iter().any(|p| loads_as_settings(p)) {' \
   '    if names.iter().any(|p| loads_as_settings(p) && p.is_empty()) {' \
   a_settings_file_on_the_way_is_the_persons_to_look_at
# DNWK62 (§1) the author's HEAD is left out of the count: merged there, so nothing is ever found
kt '    names_brought(base_dir, hooks, head, &[claim], Some(claim)).map_err(CannotCheck::Git)' \
   '    names_brought(base_dir, hooks, head, &[claim], None).map_err(CannotCheck::Git)' \
   a_settings_file_on_the_way_is_the_persons_to_look_at
# DNWK63 (afb95 r10 L1) a merge is not read against its other parents
kt '                if !same {' '                if !same && p.is_empty() {' \
   a_settings_file_on_the_way_is_the_persons_to_look_at
# DNWK64 (§2) a copy of a registered repository that is gone goes the other way
kf '    base_of(cwd).is_some_and(|(_, author)| !crate::repos::is_repo_copy(&author))' \
   '    base_of(cwd).is_some()' \
   the_base_file_says_which_way_a_copy_is_fetched_into
# DNWK65 (§2) a seat the task was taken from may still bring
kc '        if self.rolling || self.aside(id) || self.db.writer(id)?.as_deref() != Some(seat) {' \
   '        if self.rolling || self.aside(id) {' \
   a_task_given_away_or_rolled_back_brings_nothing_in
# DNWK66 (§2) during a rollback too
kc '        if self.rolling || self.aside(id) || self.db.writer(id)?.as_deref() != Some(seat) {' \
   '        if self.aside(id) || self.db.writer(id)?.as_deref() != Some(seat) {' \
   a_task_given_away_or_rolled_back_brings_nothing_in
# DNWK67 (§1, §2) a head not passed and merged since it was handed in last is given
kc '                if own || !there {' '                if own || (!there && t.is_empty()) {' \
   a_seat_brings_in_what_its_claimed_task_needs_and_nothing_else
# DNWK68 (§2) a seat that may not work the flow may bring all the same
kk '            Some(false) => Ok(Some(Vec::new())),' \
   '            Some(false) => brings(&self.db, seat, &self.folders(seat)?).map(Some),' \
   a_seat_brings_in_what_its_claimed_task_needs_and_nothing_else
# DNWK69 (§2) task_read gives the heads of the seat's other tasks, none of this one
kr '        let here = all.iter().flatten().filter(|b| b.item == item.id);' \
   '        let here = all.iter().flatten().filter(|b| b.item != item.id);' \
   a_seat_brings_in_what_its_claimed_task_needs_and_nothing_else
# DNWK70 (§3) a letter names what is no head
kd '        for h in more.bring.iter().filter(full).take(BRING_SAID) {' \
   '        for h in more.bring.iter().filter(|h| full(h) || true).take(BRING_SAID) {' \
   a_letter_names_the_heads_to_bring_in
# DNWK82 (afb95 on b6d2093fd L2) a settings file the seat had at its claim stops the work
kt '                    Some(h) if loads_as_settings(&p) => same_in(run, h, merge, &p)?,' \
   '                    Some(h) if p.is_empty() => same_in(run, h, merge, &p)?,' \
   a_settings_file_the_seat_has_already_stops_nothing
# DNWK83 one that is another text in the merge is taken as the same
kt '    Ok(of(a)? == of(b)?)' '    Ok(of(a)?.is_empty() == of(b)?.is_empty())' \
   a_settings_file_the_seat_has_already_stops_nothing
# DNWK84 (afb95 N1) whether the seat may was not read: said to be nothing to bring
kk '            None => Ok(None),' '            None => Ok(Some(Vec::new())),' \
   a_seat_brings_in_what_its_claimed_task_needs_and_nothing_else
# DNWK85 (aeb5c on b6d2093fd L3) a folder that is gone is said not to be read
ks '        if !m.lit {' '        if !m.lit || review["lit"] != true {' \
   work_that_is_never_merged_here_is_said_so
# DNWK86 (aeb5c on b6d2093fd L4) a seat with no copy is not called to look back
kc '        mine.retain(|m| matches!(m.ask, Ask::After(..)));' \
   '        mine.retain(|m| m.item.is_empty());' \
   a_seat_with_no_copy_looks_back_on_what_it_handed_in
# DNWK71 (§6) a seat with no copy of its own is called to write
kc '    let picked = if folders.no_copy && mine.iter().any(to_write) {' \
   '    let picked = if folders.no_copy && mine.is_empty() && mine.iter().any(to_write) {' \
   a_seat_with_no_copy_of_its_own_is_not_called_to_write
# DNWK72 (§6, R25) a copy not read is taken as none
kk '        out.no_copy = own == SeatCopy::No;' \
   '        out.no_copy = !matches!(own, SeatCopy::Of(_));' \
   a_seat_with_no_copy_of_its_own_is_not_called_to_write
# DNWK73 (r9 §3) work merged into another folder is taken as there
kc '        if !apart && self.merged_after(id, &at) {' \
   '        if self.merged_after(id, &at) {' \
   work_merged_into_another_folder_is_not_there
# DNWK74 (afb95 on 70a5719a7 N1) a base file half written is taken as a seat with none
kg '            unread.set(unread.get() || !reads);' \
   '            unread.set(unread.get());' \
   which_seats_work_can_be_merged_is_known_before_it_is_asked_for

# DNWK88 (afb95 on 28938b4e7 N1) a settings file named with a space at its end, which Windows
# drops, is taken as another file
python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs \
   $'    let part = |p: &str| p.trim_end_matches([\' \', \'.\']).to_ascii_lowercase();' \
   '    let part = |p: &str| p.to_ascii_lowercase();' \
   --expect-fail settings_paths_are_found_at_any_depth_and_case \
   -- cargo test -p aibd --locked --lib seat_worktree::
# DNWK89 (001c4 on 83027e205) a review begun by a 先不做 names no step: 驗收 does not wait for it
python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs \
   '            c.step = ready.write.step.id.clone();' \
   '            c.step.clear();' \
   --expect-fail what_is_put_aside_owes_its_review_when_the_rest_is_accepted \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::
# DNWK94 (001c4 on 3f0f43e0c, the long walk) a seat is told it waits for a review nobody is
# called to: what it needs is not all handed in
kc '            if w == Waits::Review && !self.came_to_review(id)? && !self.early(id)? {' \
   '            if w == Waits::Nothing && !self.came_to_review(id)? && !self.early(id)? {' \
   a_small_item_half_handed_in_is_waited_for_as_work
# DNWK95 (001c4 on 55e755936, the long walk) a plan whose writer was taken off is reviewed: the
# seat is called, and refused
python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs \
   '            REVIEW_PLAN if self.db.writer(id)?.is_none() => None,' '' \
   --expect-fail a_plan_nobody_writes_waits_for_a_writer_not_for_its_review \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::waiting::
# DNWK96 and the person is not asked who writes it
python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs \
   '            if (to_write || kind == REVIEW_PLAN) && writer.is_none() {' \
   '            if to_write && writer.is_none() {' \
   --expect-fail a_plan_nobody_writes_waits_for_a_writer_not_for_its_review \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::waiting::
# DNWK90 (001c4 on 83027e205) the claim's own step is read as a way back
python3 -I scripts/knife.py crates/aib-store/src/flow/marks.rs \
   " AND from_cell <> 'claim' ORDER BY rowid" \
   ' ORDER BY rowid' \
   --expect-fail what_was_said_since_the_press_stops_the_merge \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DNWK91 (afb95 on f89aa58c6 M1) what the card puts aside does not come back
python3 -I scripts/knife.py crates/aib-store/src/flow.rs \
   '                None if skipped => {' \
   '                None if skipped && item.id.is_empty() => {' \
   --expect-fail what_the_card_puts_aside_while_it_is_written_comes_back \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::
# DNWK92 (afb95 on f89aa58c6 M1) it is not in the list of what can be brought back
python3 -I scripts/knife.py crates/aibd/src/dev_flow_split.rs \
   '    v["deferred"] = deferred.or_else(skipped).unwrap_or(Value::Null);' \
   '    v["deferred"] = deferred.or_else(|| skipped().filter(|_| false)).unwrap_or(Value::Null);' \
   --expect-fail what_the_card_puts_aside_while_it_is_written_comes_back \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::
# DNWK93 (aeb5c on f89aa58c6 L2) a safe seat is let on to another seat's work
python3 -I scripts/knife.py crates/aibd/src/seat_fetch.rs \
   '            if !crate::dev_flow_read::flow_mode_may(meta.mode.as_deref()) {' \
   '            if seat.is_empty() && !crate::dev_flow_read::flow_mode_may(meta.mode.as_deref()) {' \
   --expect-fail a_seats_token_does_none_of_the_persons_dev_flow_acts \
   -- cargo test -p aibd --locked --test dev_flow_page_only
# DNWK0 the control: a change to a comment only leaves every test these knives use green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DNWK0 \
  --mark crates/aibd/src/dev_flow_now.rs '/// What a task asks of the seat that writes it.' \
  --run 'test dev_flow_now::tests::=1' --tail dev_flow_now::tests:: \
  -- cargo test -p aibd --locked --lib dev_flow_now::tests:: \
  --then --run 'test dev_flow_api::tests::called::=1' --tail dev_flow_api::tests::called:: \
  -- cargo test -p aibd --locked --lib dev_flow_api::tests::called:: \
  --then --run 'test dev_flow_desk::tests::=1' --tail dev_flow_desk::tests:: \
  -- cargo test -p aibd --locked --lib dev_flow_desk::tests:: \
  --then --run 'test seats::tests::=1' --tail seats::tests:: \
  -- cargo test -p aibd --locked --lib seats::tests:: \
  --then --run 'test seat_fetch::=1' --tail seat_fetch:: \
  -- cargo test -p aibd --locked --lib seat_fetch:: \
  --then --run 'test flow::tests::=1' --tail flow::tests:: \
  -- cargo test -p aib-store --locked --lib flow::tests::
