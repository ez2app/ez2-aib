#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.3.4, what each seat took (3.3.4 做法 r1 to r5; crates/aibd/src/dev_flow_usage.rs,
# crates/aib-store/src/flow/rounds.rs, the card and its page). Each knife breaks one rule and must
# turn its own test red (scripts/knife.py: BITES only when the named test is among the failed);
# each still builds under RUSTFLAGS=-Dwarnings. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-notes-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
ku() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_usage.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_usage::; }
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_usage.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::usage::; }
kr() { python3 -I scripts/knife.py crates/aib-store/src/flow/rounds.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_card.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::usage::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow-card.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
ks() { python3 -I scripts/knife.py apps/web/dist/dev-flow.css "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# FUS1 the whole conversation's count is taken as the turn's
ku 'v.get("model_usage_since_last_result")?' \
   'v.get("modelUsage")?' \
   a_turn_takes_what_was_used_since_the_one_before
# FUS2 one model's count alone
ku '        all = all.plus(counts(m, keys)?);' \
   '        all = counts(m, keys)?;' \
   a_turn_takes_what_was_used_since_the_one_before
# FUS3 a count that says less than the line's own is taken
ku '        t.output >= own.output &&' \
   '        (t.output >= own.output || own.output > 0) &&' \
   a_count_that_cannot_be_is_not_taken
# FUS4 a count no turn can have is taken
ku 'let since = since.filter(|t| believed(seat, t));' \
   'let since = since.filter(|t| believed(seat, t) || t.output > 0);' \
   a_count_that_cannot_be_is_not_taken
# FUS41 (afb95 L3) the line's own count is not held to it
ku 'usage.filter(|t| believed(seat, t))' 'usage' a_count_over_its_bound_is_no_number
# FUS43 (aeb5c L2) a count that names no model is 0
ku '    if models.is_empty() {' '    if models.len() > 99 {' a_turn_with_no_count_has_none
# FUS42 only what was written has a bound
ku ' && t.fresh <= FRESH_MAX && t.reread <= REREAD_MAX;' ';' a_count_over_its_bound_is_no_number
# FUS5 no count is 0
ku '        tokens: since.or(usage.filter(|t| believed(seat, t))),' \
   '        tokens: since.or(usage).or(Some(Tokens::default())),' \
   a_turn_with_no_count_has_none
# FUS6 the last line twice is two turns
ku 'match std::mem::replace(&mut *at, At::Between) {' \
   'match at.clone() {' \
   a_turn_runs_from_its_text_to_its_last_line
# FUS7 a program gone in a turn leaves nothing
ku '        if let At::In(start_at) = was {' \
   '        if let At::In(start_at) = std::mem::replace(&mut *self.at(), was) {' \
   a_program_gone_in_a_turn_ends_it_once
# FUS8 a last line after the turn was closed is one more
ku '            if let Some(start_at) = start_at {' \
   '            if let Some(start_at) = start_at.or_else(&begun) {' \
   a_program_gone_in_a_turn_ends_it_once

# FUS9 what is left over of a round is nobody's
kr 'if i == 0 { all % n } else { 0 }' \
   'if i > n as usize { all % n } else { 0 }' \
   a_rounds_parts_are_equal_and_add_up
# FUS10 a round goes to what is open when it is written
kr "AND s.kind = 'work' AND s.start_at < ?3" \
   "AND s.kind = 'work' AND ?3 > '' AND s.end_at IS NULL" \
   a_round_goes_to_what_was_worked_between_its_times
# FUS11 one closed at the very start counts
kr 's.end_at > ?2' \
   's.end_at >= ?2' \
   a_round_goes_to_what_was_worked_between_its_times
# FUS12 the same round again is written again
kr 'if tx.query_row(known, params![r.id], |x| x.get(0))? {' \
   'if tx.query_row(known, params![r.id], |x| x.get::<_, bool>(0))? && r.id.is_empty() {' \
   a_round_goes_to_what_was_worked_between_its_times
# FUS13 a chat is kept
kr '            if shares.is_empty() {' \
   '            if shares.is_empty() && r.id.is_empty() {' \
   a_round_is_shared_by_its_tasks_and_none_is_kept_without_one
# FUS14 a review filed is not counted
kr "t.kind = 'review' AND t.at > ?2" \
   "t.kind = 'reviewed' AND t.at > ?2" \
   a_reviewers_round_goes_to_what_it_reviewed
# FUS15 called and not filed yet: not counted
kr "c.act = 'review' AND c.state = 'on' AND c.at <= ?2" \
   "c.act = 'reviewed' AND c.state = 'on' AND c.at <= ?2" \
   a_reviewers_round_goes_to_what_it_reviewed
# FUS16 one called half-way through the round is counted
kr "c.state = 'on' AND c.at <= ?2" \
   "c.state = 'on' AND c.at <> ?2" \
   a_reviewers_round_goes_to_what_it_reviewed
# FUS17 a call taken back still counts
kr 'AND d.rowid > c.rowid AND d.at <= ?2' \
   'AND d.rowid > c.rowid AND d.at < c.at' \
   a_reviewers_round_goes_to_what_it_reviewed
# FUS18 one that writes another task has half of it on what it was only called to
kr '    if !out.is_empty() {' \
   '    if out.len() > 99 {' \
   a_reviewers_round_goes_to_what_it_reviewed

# FUS19 a seat with no number is not listed
kc '    for (seat, (first, last)) in db.reviews_by(items)? {' \
   '    for (seat, (first, last)) in db.reviews_by(&items[..0])? {' \
   a_reviewer_has_a_line_of_its_own
# FUS20 called, in a turn begun before: running
kc 'turn_of(&seat).filter(|at| since <= *at)' \
   'turn_of(&seat).filter(|at| since <= *at || !at.is_empty())' \
   a_reviewer_has_a_line_of_its_own
# FUS21 between turns is running
kc 'turn_of(&seat).filter(|at| since <= *at) else {' \
   'turn_of(&seat).or(Some(since)) else {' \
   a_reviewer_has_a_line_of_its_own
# FUS22 one review alone is from its time to the same time
kc 'self.end_at > self.start_at {' \
   'self.end_at >= self.start_at {' \
   a_reviewer_has_a_line_of_its_own
# FUS23 the alike are not told apart
kc 'several.then_some(nth)' \
   'several.then_some(nth).filter(|n| *n > all.len())' \
   an_item_above_adds_up_and_the_alike_are_told_apart
# FUS24 what is not listed is lost
kc '        if !listed {' \
   '        if !listed && t.output < 0 {' \
   what_is_not_listed_is_added_up
# FUS25 more than the project's id goes in the event (R32)
kc 'json!({ "project_id": project })' \
   'json!({ "project_id": project, "seat": e.seat })' \
   a_turns_end_tells_its_project_and_no_more
# FUS26 the project is not told
kc '        tell_page(&e.store, ev);' \
   '        if e.seat.is_empty() { tell_page(&e.store, ev); }' \
   a_turns_end_tells_its_project_and_no_more
# FUS27 what was spent on one put aside is not in the item above
kd '        .filter(|r| r.task && is_under' \
   '        .filter(|r| r.state != STATE_CANCELLED && r.task && is_under' \
   an_item_above_adds_up_and_the_alike_are_told_apart

# FUS28 no number is 0 on the page
kp "const hasNum = (r) => typeof r.output === 'number';" \
   "const hasNum = (r) => !!r;"
# FUS29 the two of one name are not told apart
kp "return u.n ? as + ' ' + u.n : as;" \
   "return as;"
# FUS30 what is read again is in the line
kp "(Number(r.output) || 0) + (Number(r.fresh) || 0)" \
   "(Number(r.output) || 0) + (Number(r.fresh) || 0) + (Number(r.reread) || 0)"
# FUS31 the line begins at 0 with turns left out
kp "sum[lineId(u)] = Number(u.before) || 0;" \
   "sum[lineId(u)] = 0;"
# FUS32 what is written and what is reviewed by one AI are one line
kp "const lineId = (u) => u.seat + '|' + u.role;" \
   "const lineId = (u) => u.seat;"
# FUS33 it moves again at each new read
kp "if (U.played || typeof" \
   "if (typeof"
# FUS34 the place it was read at is lost
kp "    show(now());" \
   "    show(-1);"
# FUS35 the keys do not reach the picture
kp "querySelectorAll('button, [tabindex=\"0\"]')" \
   "querySelectorAll('button')"
# FUS36 a picture of one turn
kp "filter((p) => hasNum(p.r)).length < 2" \
   "filter((p) => hasNum(p.r)).length < 1"
# FUS37 a colour mark for one alone
kp "if (seats.length > 1) who" \
   "if (seats.length > 0) who"
# FUS38 drawn while the page is hidden
kp "if (document.hidden || !all.some((e) => e.isIntersecting)) return;" \
   "if (!all.some((e) => e.isIntersecting)) return;"
# FUS39 split evenly is not said
kp "p.r.split ? W.u_split : ''" \
   "''"
# FUS40 it moves for those who asked for less
ks ".dfcdgb.uwait .run,.dfcdgb.ugo .run{animation:none;stroke-dasharray:none;stroke-dashoffset:0}" \
   ".dfcdgb.uwait .run{animation:none}"
