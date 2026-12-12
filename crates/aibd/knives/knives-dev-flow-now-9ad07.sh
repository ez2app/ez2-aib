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
# DNWK4 what a task needs is not looked at
kc '                unmet: self.unmet(seat, id)?,' '                unmet: None,' \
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
# DNWK8 (18992) another seat's work nobody reviewed is there once the base holds it
kc '        if s.reviewed && !lit {' '        if s.reviewed && !lit && id.is_empty() {' \
   anothers_work_is_there_once_it_is_passed_and_merged
# DNWK9 合回 lit by the review list alone: nobody is called and the task stays in 審成果
kc '            return Ok((here && last).then_some(done.id));' \
   '            return Ok((here && last && false).then_some(done.id));' \
   a_review_lit_by_the_list_alone_does_not_stay_there
# DNWK10 the one who wrote the work is waited for as its reviewer
kc '        if need > 1 {' '        if need > 9 {' \
   who_wrote_the_work_is_not_waited_for_as_its_reviewer
# DNWK11 a head met by a reviewer does not call the writer
kc '        if s.handed && self.head_moved(done.as_deref())? {' \
   '        if s.handed && self.head_moved(done.as_deref())? && id.is_empty() {' \
   a_head_that_moved_calls_the_writer_and_not_the_reviewers

# ---- the letters and the now (dev_flow_desk.rs) ----
# DNWK12 the answer does not say what is to be done now
kk '                body["now"] = self.view(seat);' '                let _ = self.view(seat);' \
   a_seats_answer_says_what_it_is_to_do_now
# DNWK13 naming a seat is not followed by a look at the seats
kk '    (crate::dev_flow_graph::LAYOUT_SET, WORDS),' \
   '    (crate::dev_flow_graph::LAYOUT_SET, WORDS), (crate::dev_flow_api::ITEM_ASSIGN, WORDS),' \
   every_act_changes_the_calls_or_says_why_not
# DNWK14 a mode not read takes the calls back, and they are told again once it is
kk '                None => return Ok(None),' '                None => Vec::new(),' \
   a_mode_not_read_takes_no_call_back

# ---- a head met, the merged marks (dev_flow_steps.rs) ----
# DNWK15 a reviewer meets another head: not kept, the writer is never called
ks '            self.seen_moved(&done.id, &now, f.now);' '            let _ = &now;' \
   a_head_that_moved_calls_the_writer_and_not_the_reviewers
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

# DNWK0 the control: nothing changed, every test these knives use is green (R18)
cargo test -p aibd --locked --lib dev_flow_now::tests::
cargo test -p aibd --locked --lib dev_flow_api::tests::called::
