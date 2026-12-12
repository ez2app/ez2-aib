#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.3.3, 記一筆 (3.3 做法 r3 §4, 補 r4-r5; crates/aibd/src/dev_flow_notes.rs,
# crates/aib-store/src/flow/notes.rs, and where the tool and the read say them). Each knife breaks one rule and must turn its own test red
# (scripts/knife.py: BITES only when the named test is among the failed); each still builds under
# RUSTFLAGS=-Dwarnings. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-misdo-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_notes.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::notes::; }
kl() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_lookback.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::notes::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_tool.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_tool::; }
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_read.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::notes::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::notes::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow/notes.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }
kx() { python3 -I scripts/knife.py crates/aib-store/src/flow/notes.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::notes::; }
kd() { python3 -I scripts/knife.py crates/aib-store/src/flow/notes.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::; }

# DSKK5 (3.3.8) a task put aside on the page still takes notes, and gives them to its writer
kx '    if aside_in(c, item)? {' \
   '    if item.is_empty() && aside_in(c, item)? {' \
   a_task_put_aside_takes_and_gives_no_note_until_it_is_back
# FNT1 a 202, or another answer not done, carries notes
kn 'body.is_object() && (status == StatusCode::OK || first)' \
   'body.is_object() && (status.is_success() || first)' \
   the_writers_next_answer_carries_the_note
# FNT2 every 409 carries notes
kn 'status == StatusCode::CONFLICT && body["code"] == NOTES_FIRST' \
   'status == StatusCode::CONFLICT || body["code"] == NOTES_FIRST' \
   the_writers_next_answer_carries_the_note
# FNT3 a note given again is said as new
kn 'json!(g.again)' \
   'json!(g.again && false)' \
   the_writers_next_answer_carries_the_note
# FNT4 a blank note is taken
kn '    if s.trim().is_empty() || s' \
   '    if s' \
   the_page_writes_a_note_and_a_seat_does_not
# FNT5 the answer that waits goes without its notes
kn '    let may = r.status() == StatusCode::OK ||' \
   '    let may = r.status() == StatusCode::CREATED ||' \
   a_note_is_not_handed_to_an_asker_that_hung_up
# FNT6 the sheet is taken with a note not handed over
kl '    if !unseen.is_empty() {' \
   '    if false && !unseen.is_empty() {' \
   the_sheet_waits_for_the_note_and_answers_it
# FNT7 the sheet is taken with a note left out
kl '    let notes_off = !left.is_empty() ||' \
   '    let notes_off =' \
   the_sheet_waits_for_the_note_and_answers_it
# FNT8 a line of a note with a rev is taken
kl '(None | Some(MSG), Some(_)) | (Some(NOTE), None)' \
   '(None | Some(MSG), Some(_)) | (Some(NOTE), _)' \
   the_sheet_waits_for_the_note_and_answers_it
# FNT9 a note goes a third time
kd '    open.retain(|(_, _, here)| *here < NOTE_TIMES);' \
   '    open.retain(|(_, _, here)| *here <= NOTE_TIMES);' \
   a_note_goes_twice_in_one_conversation_and_to_the_writer_alone
# FNT10 a conversation not known yet is another one
kd 'matches!((s, session), (Some(a), Some(b)) if a != b)' \
   's.as_deref() != session' \
   a_note_goes_twice_in_one_conversation_and_to_the_writer_alone
# FNT11 the writer before waits for a note no answer carries
kd 'writer_in(&c, item)?.as_deref() != Some(seat) || done_in(&c, item)?' \
   'seat.is_empty() || done_in(&c, item)?' \
   a_note_goes_twice_in_one_conversation_and_to_the_writer_alone
# FNT12 the new ones wait for the old
kd '    open.sort_by_key(|(_, _, here)| *here > 0);' \
   '    open.sort_by_key(|(_, _, here)| *here == 0);' \
   an_answer_carries_five_notes_and_the_new_ones_first
# FNT13 the characters of one answer are not held
kd '(chars > NOTES_CHARS && n > 0)' \
   '(chars > NOTES_CHARS && n > 9)' \
   an_answer_carries_five_notes_and_the_new_ones_first
# FNT14 the notes are put in by what follows the act: one that hung up is counted as handed over
kn '    let after = move |r| crate::dev_flow_desk::after_act(of, to, r);' \
   '    let (o, s, k, t) = (opened.clone(), store.clone(), kind.clone(), seat.clone()); let after = move |r| async move { let r = crate::dev_flow_desk::after_act(of, to, r).await; hand_over(o, s, &k, t, r).await };' \
   a_note_is_not_handed_to_an_asker_that_hung_up
# FNT15 the refused sheet gives the ids alone
kn '        if i >= whole {' \
   '        if i + 9 >= whole {' \
   the_sheet_waits_for_the_note_and_answers_it
# FNT16 the words of every note in one answer
kn '    let whole = fits(notes.iter().copied());' \
   '    let whole = fits(notes.iter().copied()).max(notes.len());' \
   many_notes_are_all_named_and_their_words_held_to_one_answer
# FNT17 a note goes to the seat that wrote the task before too
kd 'if writer_in(c, &item)?.as_deref() != Some(seat) || done_in(c, &item)? {' \
   'if writer_in(c, &item)?.is_none() || done_in(c, &item)? {' \
   a_note_goes_twice_in_one_conversation_and_to_the_writer_alone
# FNT18 a reviewer reads the notes of the seat that writes
kr '        Reads::Reviewer => Vec::new(),' \
   '        Reads::Reviewer => db.notes_on(&item.id).map_err(read_failed)?.into_iter().map(|(n, _)| n).collect(),' \
   many_notes_are_all_named_and_their_words_held_to_one_answer
# FNT19 a character nobody sees is taken
kn '    if s.chars().any(crate::dev_flow_tickets::hidden) {' \
   '    if false && s.chars().any(crate::dev_flow_tickets::hidden) {' \
   the_page_writes_a_note_and_a_seat_does_not
# FNT20 a longer note is taken
kn 's.chars().count() > NOTE_TEXT_MAX {' \
   's.chars().count() > NOTE_TEXT_MAX + 1 {' \
   the_page_writes_a_note_and_a_seat_does_not
# FNT21 the words are in the event
kn '            "note_id": n.id,' \
   '            "note_id": n.id, "text": n.text,' \
   a_notes_events_have_none_of_its_words
# FNT22 a seat writes a note
ka 'FlowAct::NoteAdd => WhoMay::PageOnly,' \
   'FlowAct::NoteAdd => WhoMay::PageAndSeat,' \
   the_page_writes_a_note_and_a_seat_does_not
# FNT23 the person's notes are said among the data
kt '    if notes.is_empty() {' \
   '    if !notes.is_empty() {' \
   the_persons_notes_are_said_apart_and_a_tickets_own_are_not
# FNT24 a note is written on an item of the breakdown before
ks '            if !now.iter().any(|i| i.id == item.id) {' \
   '            if false && !now.iter().any(|i| i.id == item.id) {' \
   an_item_of_the_breakdown_before_has_no_card_and_no_timeline
# FNT25 a note on an item above goes to nobody
kx '        at = parent;' \
   '        at = parent.filter(|_| false);' \
   a_note_above_goes_to_each_writer_under_it
# FNT26 the first time in another conversation is said as again
kd '        again: here > 0,' \
   '        again: all > 0 || here > 0,' \
   a_note_goes_twice_in_one_conversation_and_to_the_writer_alone
# FNT27 the answer of a later sheet is written too
kd '         WHERE NOT EXISTS (SELECT 1 FROM note_acks WHERE note = ?1 AND seat = ?2)",' \
   '         WHERE ?1 IS NOT NULL",' \
   two_at_once_are_two_times_and_the_first_answer_stays
# FNT28 another's words begin a line of their own by a break JSON leaves
kt '        s = s.replace(raw, said);' \
   '        s = s.replace(raw, raw); let _ = said;' \
   the_persons_notes_are_said_apart_and_a_tickets_own_are_not
# FNT29 a refusal's notes are said among its data
kt '        Some((status, (data, notes))) if !notes.is_empty() => {' \
   '        Some((status, (data, notes))) if notes.len() == 1 => {' \
   the_persons_notes_are_said_apart_and_a_tickets_own_are_not
# FNT30 a partial sheet keeps no answer to a note
python3 -I scripts/knife.py crates/aib-store/src/flow.rs \
   '            for a in &acks {' \
   '            for a in acks.iter().filter(|_| row.status != LOOKBACK_PARTIAL) {' \
   --expect-fail a_partial_sheet_keeps_the_answer_to_a_note \
   -- cargo test -p aibd --locked --lib a_partial_sheet_keeps_the_answer_to_a_note
# FNT31 a seat in a turn is told by a letter
kn 'call.may(seat) != Some(true) || !call.idle(seat)' \
   'call.may(seat) != Some(true)' \
   an_idle_writer_is_told_notes_wait_and_not_what_they_say
# FNT32 the letters for the same notes have no end
kn 'if w.told >= NOTE_WAKES || !crate' \
   'if w.told > 99 || !crate' \
   an_idle_writer_is_told_notes_wait_and_not_what_they_say
# FNT33 a letter that did not go is counted
kn '        tracing::warn!(seat = %seat, code, "dev-flow: a seat not told of its notes");' \
   '        db.note_woken(seat, &w, at)?; tracing::warn!(code, "not told");' \
   a_seat_whose_turn_it_is_not_is_not_told
# FNT34 a seat is told of the notes of a task that is not its turn
kx '            if at_work_in(&c, seat, task)? {' \
   '            if at_work_in(&c, seat, task)? || !task.is_empty() {' \
   a_seat_whose_turn_it_is_not_is_not_told
# FNT35 what was handed over is told of again
kx '        let fresh = open.into_iter().filter(|(_, _, here)| *here == 0);' \
   '        let fresh = open.into_iter().filter(|(_, _, here)| *here < 9);' \
   an_idle_writer_is_told_notes_wait_and_not_what_they_say
# FNT0 the control: a change to a comment only must leave every test of it green (R18)
python3 -I - crates/aibd/src/dev_flow_notes.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// A note as an answer gives it."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FNT0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::notes::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines()
          if ln.startswith("test dev_flow_api::tests::notes::") and ln.rstrip().endswith(" ok"))
ok = p.returncode == 0 and ran >= 5
print(f"KNIFE FNT0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
