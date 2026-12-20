#!/usr/bin/env bash
# aib-knives: os=unix
# 問答 qa_pairs.rs (18992 DESIGN-qa-pair-aibd r4; afb95 REVIEW-qa-pair-aibd-r0 + appendix 1;
# 9ad07 r6; QP20–QP27 9ad07 / b58db / afb95 12-18 letters in a turn, mixed; QY1–QY10 afb95 REVIEW-r45-qa-AB B + M3, who answered): a question takes its turns' answers until the next one, a write not the person's
# freezes it, a failed write leaves nothing, nothing secret is kept, cards look only in pending
# and show a link as it would go out. Each rule, broken, turns its own test red. Run from the
# repo root. Not cut alone (two layers): a deleted pair revived (the pair is gone from the
# list and its open mark both); a link with user@ (the @ check, and the host's label check that refuses
# '@' too: QP19 missed in receipt 18992-r44qa-d91107c16 and was taken out).
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
qk() { python3 -I scripts/knife.py crates/aibd/src/qa_pairs.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "qa_pairs::tests::$3"; }
# QP1 (9ad07 r1) a new question does not take the seat's answers: the old pair keeps them
qk '            d.open.insert(seat.to_owned(), id.clone());' \
   '            if seat.is_empty() { d.open.insert(seat.to_owned(), id.clone()); }' \
   a_question_takes_the_answers_of_its_turns_until_the_next_question
# QP2 (r2) a write not the person's does not freeze the open pair
qk '            let Some(id) = d.open.remove(seat) else {' \
   '            let Some(id) = d.open.remove(seat).filter(|_| seat.is_empty()) else {' \
   a_write_that_is_not_the_persons_freezes_the_pair
# QP3 (appendix 1 L1) a failed person's write leaves its pair
qk '                d.pairs.retain(|p| &p.id != id);' \
   '                d.pairs.retain(|p| &p.id != id || !seat.is_empty());' \
   a_failed_persons_write_leaves_nothing
# QP4 (r4 §2.3) text typed into the turn under way makes a new pair
qk '            if !fresh {' '            if !fresh && seat.is_empty() {' \
   text_typed_into_the_turn_is_added_and_a_new_turn_supersedes
# QP5 (001c4) aibd stopping for a swap gives the question up
qk '        if by != "api" {' '        if by != "api" && by.is_empty() {' \
   a_stop_ends_a_question_unanswered_and_a_swap_does_not
# QP6 (r2 thread) codex's agentMessage is not its answer
qk '                    said.insert(seat.to_owned(), (text.to_owned(), false));' \
   '                    said.insert(seat.to_owned(), (text.get(..0).unwrap_or_default().to_owned(), false));' \
   a_codex_answer_is_its_last_agent_message
# QP7 (R32) a text that looks like a token is kept
qk '            let secret = crate::chat_keep::secretish(words);' \
   '            let secret = crate::chat_keep::secretish(words) && words.is_empty();' \
   a_secret_is_not_kept_and_a_long_text_is_cut
# QP8 a cut answer is not said to be cut
qk '                p.a_cut = long || a_cut;' '                p.a_cut = a_cut && long;' \
   a_secret_is_not_kept_and_a_long_text_is_cut
# QP9 (R29) an unknown key is taken
qk '        only(body, &["scope", "seat", "q", "limit", "before"])?;' \
   '        only(body, &["scope", "seat", "q", "limit", "before", "x"])?;' \
   the_list_takes_only_its_keys_and_pins_first
# QP10 a pinned pair is not first
qk '                    .cmp(&a.pinned)' '                    .cmp(&b.pinned)' \
   the_list_takes_only_its_keys_and_pins_first
# QP11 (r4 §3) a full seat gets one more pair
qk '            if mine >= SEAT_MAX || d.pairs.len() >= ALL_MAX {' \
   '            if mine > SEAT_MAX || d.pairs.len() >= ALL_MAX {' \
   a_full_seat_refuses_a_new_pair_and_drops_none
# QP12 (aeb5c) an outline point is longer than 12 characters
qk '        let p: String = p.chars().take(POINT_MAX).collect();' \
   '        let p: String = p.chars().take(POINT_MAX * 2).collect();' \
   the_outline_is_taken_by_rule
# QP13 (r3) a code fence is read into the outline
qk '            fence = !fence;' '            fence = fence && t.is_empty();' \
   the_outline_is_taken_by_rule
# QP14 (39ac5) the outline's first point is not the answer's first sentence
qk '            first = Some(first_sentence(&plain(t)));' \
   '            first = Some(plain(t).clone() + &first_sentence(&plain(t))[..0]);' \
   the_outline_is_taken_by_rule
# QP15 (afb95 L2) a file card reads outside pending
qk '        let in_scope = pending.is_some_and(|r| under(&path, r));' \
   '        let in_scope = pending.is_some_and(|r| under(&path, r) || path.starts_with(r.parent().unwrap_or(r)));' \
   cards_say_what_is_named_and_look_only_in_pending
# QP16 (afb95 N2 / appendix 1 N1) a link keeps its query
qk "    let rest = rest.split(['?', '#']).next().unwrap_or_default();" \
   "    let rest = rest.split(['\\u{0}']).next().unwrap_or_default();" \
   cards_say_what_is_named_and_look_only_in_pending
# QP17 (appendix 1 N1) a host is not shown in punycode
qk '            labels.push(punycode(&l)?);' '            labels.push(punycode(&l).map(|_| l.clone())?);' \
   cards_say_what_is_named_and_look_only_in_pending
# QP18 (afb95 L1) more than three link cards a pair
qk '            if links >= LINKS_MAX {' '            if links >= LINKS_MAX * 2 {' \
   cards_say_what_is_named_and_look_only_in_pending
# QP20 (9ad07 12-18) a letter into a turn under way freezes the question (reason: letter_in_turn_froze)
qk '            return self.letter_in_turn(seat);' '            if seat.is_empty() { return self.letter_in_turn(seat); }' \
   a_letter_into_a_turn_under_way_leaves_the_question_to_that_turns_answer
# QP21 (9ad07 12-18) a letter that starts a turn freezes nothing (reason: fresh_letter_not_frozen)
qk '    pub fn other_writes(&self, seat: &str, fresh: bool) -> Undo {' \
   '    pub fn other_writes(&self, seat: &str, fresh: bool) -> Undo { let fresh = fresh && seat.is_empty();' \
   a_letter_into_a_turn_under_way_leaves_the_question_to_that_turns_answer

# QP22 (b58db / 9ad07 12-18) a letter into the turn under way is not recorded as mixed (reason: mixed_not_recorded)
qk '            p.mixed = true;' '            p.mixed |= seat.is_empty();' \
   the_persons_texts_in_a_turn_a_letter_started_are_one_mixed_pair
# QP23 a pair asked inside a turn a letter started is not mixed (reason: mixed_not_recorded)
qk '                mixed: !fresh,' '                mixed: !fresh && seat.is_empty(),' \
   the_persons_texts_in_a_turn_a_letter_started_are_one_mixed_pair
# QP24 every pair reads mixed (reason: own_turn_mixed)
qk '                mixed: !fresh,' '                mixed: !fresh || !seat.is_empty(),' \
   the_persons_texts_in_a_turn_a_letter_started_are_one_mixed_pair
# QP25 (afb95 L1) the letters are not counted (reason: letters_not_counted)
qk '            p.letters_in_turn = p.letters_in_turn.saturating_add(1);' '            p.letters_in_turn = p.letters_in_turn.saturating_add(u32::from(seat.is_empty()));' \
   the_persons_texts_in_a_turn_a_letter_started_are_one_mixed_pair
# QP26 a failed letter write keeps its count (reason: failed_letter_counted)
qk '                    p.letters_in_turn = *letters_in_turn;' '                    p.letters_in_turn = *letters_in_turn + 1;' \
   the_persons_texts_in_a_turn_a_letter_started_are_one_mixed_pair
# QP27 the list never says mixed (reason: mixed_not_recorded)
qk '        if p.mixed {' '        if p.mixed && p.seat.is_empty() {' \
   the_persons_texts_in_a_turn_a_letter_started_are_one_mixed_pair
# QY1 (afb95 REVIEW-r45-qa-AB B1) a name keeps its control characters and line breaks (reason: hidden_kept)
qk '    c.is_control()' '    (c.is_control() && c == char::MAX)' \
   a_seats_answer_carries_who_answered_then
# QY2 (B1) a name keeps zero-width and direction characters (reason: hidden_kept)
qk '        || crate::skills_page::is_invisible(c)' '        || (crate::skills_page::is_invisible(c) && c == char::MAX)' \
   a_seats_answer_carries_who_answered_then
# QY3 (B1) a name keeps the other format characters (reason: hidden_kept)
qk "            | '\\u{FFF9}'..='\\u{FFFB}'" "            | '\\u{FFFA}'..='\\u{FFFB}'" \
   a_seats_answer_carries_who_answered_then
# QY4 (B2) a cut name is not marked (reason: cut_not_marked)
qk "        out.push('…');" "        out.push(' ');" \
   a_seats_answer_carries_who_answered_then
# QY5 (B2) a name is kept past 40 characters (reason: cut_not_marked)
qk '    let mut out: String = kept.iter().take(BY_NAME_MAX).collect();' '    let mut out: String = kept.iter().take(BY_NAME_MAX + 1).collect();' \
   a_seats_answer_carries_who_answered_then
# QY6 (B3) a model not in the model words' form is kept (reason: bad_model_kept)
qk '                .filter(|m| crate::model_live::value_ok(m))' '                .filter(|m| crate::model_live::value_ok(m) || !m.is_empty())' \
   a_seats_answer_carries_who_answered_then
# QY7 (B6) a later answer keeps the earlier by (reason: cut_not_marked)
qk '            p.by = who.map(|w| By {' '            p.by = who.filter(|_| p.by.is_none()).map(|w| By {' \
   a_seats_answer_carries_who_answered_then
# QY8 the list never says by (reason: by_code_missing)
qk '        if let Some(b) = &p.by {' '        if let Some(b) = p.by.as_ref().filter(|b| b.seat.is_empty()) {' \
   a_seats_answer_carries_who_answered_then

# QY9 (M3, appendix 3) `by` read outside view() on another receiver (reason: by_feeds_a_decision)
qk '            p.by = who.map(|w| By {' '            let _x = { let pair = &*p; pair.by.is_some() }; p.by = who.map(|w| By {' \
   a_seats_answer_carries_who_answered_then
# QY10 (M3) the scan takes `by` inside a longer name as the word (reason: by_feeds_a_decision)
qk '!l[i + w.len()..].starts_with(id)' '(!l[i + w.len()..].starts_with(id) || true)' \
   a_seats_answer_carries_who_answered_then
