#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.3.3, 記一筆 (3.3 做法 r3 §4, 補 r4-r5; crates/aibd/src/dev_flow_notes.rs,
# crates/aib-store/src/flow/notes.rs). Each knife breaks one rule and must turn its own test red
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
kd() { python3 -I scripts/knife.py crates/aib-store/src/flow/notes.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::; }

# FNT1 a 202, or another answer not done, carries notes
kn 'body.is_object() && (status == StatusCode::OK || first)' \
   'body.is_object() && (status.is_success() || first)' \
   the_writers_next_answer_carries_the_note
# FNT2 every 409 carries notes
kn 'status == StatusCode::CONFLICT && body["code"] == NOTES_FIRST' \
   'status == StatusCode::CONFLICT || body["code"] == NOTES_FIRST' \
   the_writers_next_answer_carries_the_note
# FNT3 a note given again is said as new
kn 'json!(g.times > 1)' \
   'json!(g.times > 9)' \
   the_writers_next_answer_carries_the_note
# FNT4 a blank note is taken
kn '    !s.trim().is_empty() && s' \
   '    s' \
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
kd '(chars > NOTES_CHARS && !out.is_empty())' \
   '(chars > NOTES_CHARS && out.is_empty())' \
   an_answer_carries_five_notes_and_the_new_ones_first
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
