#!/usr/bin/env bash
# aib-knives: os=unix
# 從舊對話分出新席, 「只帶摘要」 (crates/aibd/src/seat_branch.rs): what goes along is the old seat's own,
# quoted, with no key in it; no right goes along and what was off stays off; the old seat is only read;
# the same request again opens and says nothing twice. Each rule broken turns its test red. From the repo root.
set -euo pipefail
umask 022  # self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
u() { python3 -I scripts/knife.py crates/aibd/src/seat_branch.rs "$1" "$2" --expect-fail "seat_branch::tests::$3" \
        -- cargo test -p aibd --locked --lib "seat_branch::tests::$3"; }
e() { python3 -I scripts/knife.py crates/aibd/src/seat_branch.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_branch "$3"; }
s() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_branch "$3"; }
ONE=a_seat_is_branched_with_a_summary_and_the_old_one_is_as_it_was
OFF=what_the_old_seat_had_off_is_off_and_only_the_built_in_page_branches
ALONG=the_brain_and_model_go_along_and_what_is_gone_is_said
# SB1 a branched seat with every right
u '"safe" | "work")' '"safe" | "work" | "dgrs")' only_what_is_asked_for_is_taken_and_the_mode_is_always_asked
# SB2 a way this version does not have is taken as a summary
u 'if a.how != "summary" {' 'if a.how.is_empty() {' only_what_is_asked_for_is_taken_and_the_mode_is_always_asked
# SB3 a site seat's customers go into another seat
u 'Some("host") | Some(crate::site_seat::MODE)' 'Some("host")' a_seat_with_others_data_or_put_away_is_not_branched
# SB4 an archived seat is branched
u '    if archived {' '    if archived && mode.is_none() {' a_seat_with_others_data_or_put_away_is_not_branched
# SB5 the same key for another seat answers this one
u 'format!("{}\n{}", a.seat_id, a.seen_tag)' 'a.seen_tag.clone()' the_open_key_is_another_for_another_seat_or_conversation
# SB6 a change waiting for the old seat's restart is not read
u '.chain(r.pending.as_ref())' '.take(1)' what_the_old_seat_had_off_stays_off_and_nothing_it_had_more_goes_along
# SB7 a row that cannot be read is taken as all on
u '            .ok_or(INTERNAL)?;' '            .unwrap_or_else(|| crate::perm_apply::mode_items(base));' what_the_old_seat_had_off_stays_off_and_nothing_it_had_more_goes_along
# SB8 what was off is on again
u 'filter(|k| !off.contains(k)).collect();' 'filter(|k| !off.contains(k) || *k == "brain").collect();' what_the_old_seat_had_off_stays_off_and_nothing_it_had_more_goes_along
# SB9 a helper's words go along as the seat's
u 'filter(|s| !s.aside)' 'filter(|s| !s.aside || !s.user)' the_last_turns_are_the_conversations_own_and_one_answer_is_one_turn
# SB10 each part of an answer counts as a turn
u 'if t.to_it == s.user =>' 'if t.to_it == s.user && s.text.is_empty() =>' the_last_turns_are_the_conversations_own_and_one_answer_is_one_turn
# SB11 more turns than said
u 'saturating_sub(TURNS);' 'saturating_sub(TURNS + 1);' the_last_turns_are_the_conversations_own_and_one_answer_is_one_turn
# SB12 a known key is not masked
u 'for word in crate::secret_mask::mask(&line).split_inclusive' 'for word in line.split_inclusive' keys_are_taken_out_and_what_a_note_needs_is_kept
# SB13 a long run that looks like a key goes along
u 'if crate::chat_keep::secretish(word) &&' 'if word.is_empty() &&' keys_are_taken_out_and_what_a_note_needs_is_kept
# SB14 a commit id is taken for a key
u '(bare.len() == 40' '(bare.len() == 41' keys_are_taken_out_and_what_a_note_needs_is_kept
# SB15 a long name is taken for a key
u 'p.len() <= 20 &&' 'p.len() <= 2 &&' keys_are_taken_out_and_what_a_note_needs_is_kept
# SB16 a character no one sees goes along
u '.filter(|c| !crate::skills_page::is_invisible(*c))' '.filter(|c| *c != '"'\\u{7f}'"')' keys_are_taken_out_and_what_a_note_needs_is_kept
# SB17 the end of a long answer is lost
u '    if !tail {' '    if !tail || max < 200 {' a_cut_is_whole_characters_and_says_so
# SB18 only the first line is quoted
u '        out.push_str(BAR);' '        out.push_str(if out.is_empty() { BAR } else { "" });' no_line_of_the_old_seat_stands_outside_the_quote
# SB19 another line end is left in the quote
u '.filter(|c| !crate::skills_page::is_invisible(*c))' '.filter(|c| *c == '"'\\u{2028}'"' || !crate::skills_page::is_invisible(*c))' no_line_of_the_old_seat_stands_outside_the_quote
# SB20 it grows past what one line takes
u 'sum::<usize>() > QUOTED_MAX' 'sum::<usize>() > QUOTED_MAX * 9' the_oldest_turns_give_way_and_it_is_said
# SB21 turns that did not fit are not said
u '    if from > 0 && n > 0 {' '    if from > 0 && n > 99 {' the_oldest_turns_give_way_and_it_is_said
# SB22 a note that cannot be read is said to be none
u '        None if k.note_unread =>' '        None if k.note_unread && k.now.is_some() =>' what_is_not_there_is_said_not_made_up
# SB23 a note is read through a link in the seat's folder
u 'crate::preview::read_copyable(root, &parts?, max).ok()?' 'std::fs::read(path).ok().filter(|b| parts.is_some() && b.len() as u64 <= max)' a_note_is_read_in_the_seats_places_and_through_no_link
# SB24 the conversation was changed since the page saw it
e '!= a.seen_tag {' '!= a.seen_tag && a.seen_tag.is_empty() {' $ONE
# SB25 the page is given the conversation's id
e '"tag": tag(m.resume_id.as_deref()),' '"tag": m.resume_id,' $ONE
# SB26 pressed again, the seat is told again
s '1 => format!("branch:{seat_id}"),' '1 => format!("branch:{seat_id}:{}", crate::guard::request_id()),' $ONE
# SB27 a note changed after it was said to be done is not said to be
e 'is_some_and(|s| s != sha)' 'is_some_and(|s| s == sha)' $ONE
# SB28 which seat it came from is not kept
e 'json!({"from": a.seat_id, "how": a.how});' 'json!({"how": a.how});' $ONE
# SB29 another seat's note goes along
e '    if !crate::seat_clear::path_ours(' '    if h.path.is_empty() && !crate::seat_clear::path_ours(' $OFF
# SB30 the note is put in the new folder with its keys
e '.map(|n| plain(&n.text))' '.map(|n| n.text.clone())' $OFF
# SB31 what the old seat had off is not handed to the open
e 'opened_by, Some(along))' 'opened_by, Some(Along { perm: None, ..along }))' $OFF
# SB32 a model of another brand
e '.filter(|_| m.model_pinned && provider == m.provider);' '.filter(|_| m.model_pinned);' $ALONG
# SB33 a brain that is gone is not said
e 'None => left.push("brain"),' 'None => left.clear(),' $ALONG
# SB34 a user's own page looks (it says where the persona may connect)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  'let own_page = !page.carried && !held_as_user_page(&page).await;' 'let own_page = !page.carried;' \
  --expect-fail "$OFF" -- cargo test -p aibd --locked --test seat_branch "$OFF"
# SB35 the open drops what the old seat gives
python3 -I scripts/knife.py crates/aibd/src/seats.rs \
  'Some(b) => ([carry, b.carry].concat(), perm.or(b.perm)),' 'Some(b) => (carry, perm.or(b.perm)),' \
  --expect-fail "$OFF" -- cargo test -p aibd --locked --test seat_branch "$OFF"
# SB36 given late, the first line comes as another seat's letter
python3 -I scripts/knife.py crates/aibd/src/seat_send.rs \
  '    if by_branch(r) {' '    if by_branch(r) && by_flow(r) {' \
  --expect-fail seat_send::tests::a_call_in_a_thread_says_where_and_how_to_answer -- cargo test -p aibd --locked --lib seat_send::tests::a_call_in_a_thread_says_where_and_how_to_answer
# SB37 words that could not be written are never written again
s '        if !never_written(&r) {' '        if !never_written(&r) || n > 0 {' $ONE
# SB38 a seat raised for a time gives on what it had off
u '.chain(before)' '.chain(before.filter(|_| row.is_none()))' what_the_old_seat_had_off_stays_off_and_nothing_it_had_more_goes_along
# SB39 a note of short lines grows past what one line takes
u "if c == '\\n' { BAR.len() } else { 0 }" "if c == '\\0' { BAR.len() } else { 0 }" short_lines_do_not_grow_past_what_one_line_takes
# SB40 the same request again asks the old seat first, which may be put away by now
e 'crate::seats::page_opened(&st, &open_key(&a))' 'crate::seats::page_opened(&st, &a.idem_key)' $ONE
# SB41 a bot is opened, which is told nothing
e '    if crate::bot::is_bot(provider) {' '    if provider.is_empty() {' $OFF
# SB42 the whole note is put in the new folder unquoted
e '(head + &quoted(t)).into_bytes()' '(head + t).into_bytes()' $OFF
# SB43 the new seat is not told where the whole note is
e 'whole.is_some().then_some(at.as_str())' 'whole.is_none().then_some(at.as_str())' $OFF
