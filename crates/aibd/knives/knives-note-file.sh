#!/usr/bin/env bash
# aib-knives: os=unix
# NF: a seat's note is kept in the 1.x form straight in the brain's folder, under a uid nobody has
# (note_file.rs, note_uids.rs), and is taken back only when aibd's row, the SHA-256 and the note id
# all fit (brain_note.rs). Each rule, broken, turns its own test red.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
nf() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
ne() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail work_seats_notes_are_1x_notes_each_with_a_uid_of_its_own \
        -- cargo test -p aibd --locked --test brain_note_new_form work_seats_notes_are_1x_notes_each_with_a_uid_of_its_own; }
# NF0 the control: a comment changed, nothing may turn red
cargo run -q --locked -p aib-xtask -- knife-control --name NF0 \
  --mark crates/aibd/src/note_file.rs '/// What a note with no words to name it by is called.' \
  --run 'test brain_note::tests::a_take_back_needs_the_record_the_sha_and_the_note_id=1' --tail aibd \
  -- cargo test -p aibd --locked --lib brain_note::tests::a_take_back_needs_the_record_the_sha_and_the_note_id
# NF1 a file someone changed is taken back
nf crates/aibd/src/brain_note.rs '    if sha_hex(bytes) != own.sha {' '    if own.sha.is_empty() {' brain_note::tests::a_take_back_needs_the_record_the_sha_and_the_note_id
# NF2 what the file says it is is not asked: a person's own note goes with a forged row
nf crates/aibd/src/brain_note.rs '    if !crate::note_file::is_note(rel, bytes, own.note_id, own.code) {' \
   '    if bytes.is_empty() {' brain_note::tests::a_take_back_needs_the_record_the_sha_and_the_note_id
# NF3 any note aibd wrote goes with the row of another
nf crates/aibd/src/note_file.rs '    named && r.note_id() == Some(note_id) && r.seat() == Some(code)' \
   '    named && !note_id.is_empty() && r.seat() == Some(code)' brain_note::tests::a_take_back_needs_the_record_the_sha_and_the_note_id
# NF4 a note of another seat is moved
nf crates/aibd/src/note_file.rs '    named && r.note_id() == Some(note_id) && r.seat() == Some(code)' \
   '    named && r.note_id() == Some(note_id) && r.seat().is_some()' brain_note::tests::a_take_back_needs_the_record_the_sha_and_the_note_id
# NF5 a note put under another name is moved
nf crates/aibd/src/note_file.rs '        Form::Aib2 => r.uid().is_some_and(|u| name.strip_suffix(".md") == Some(u)),' \
   '        Form::Aib2 => r.uid().is_some_and(|_| name.ends_with(".md")),' \
   note_file::tests::a_file_is_a_seats_note_only_by_its_name_its_note_id_and_its_seat
# NF6 a note of the earlier form is moved from a place aibd never wrote it to
nf crates/aibd/src/note_file.rs '        Form::BrainNote => crate::brain_note::note_rel_ok(rel, code),' \
   '        Form::BrainNote => !rel.is_empty(),' \
   note_file::tests::a_file_is_a_seats_note_only_by_its_name_its_note_id_and_its_seat
# NF7 the longest note is read short and can never be taken back
nf crates/aibd/src/brain_note.rs 'const FILE_MAX: u64 = TEXT_MAX as u64 * 4;' \
   'const FILE_MAX: u64 = TEXT_MAX as u64 * 2;' \
   brain_note::tests::the_largest_note_can_be_taken_back
# NF8 the seat's text is not in a fence
nf crates/aibd/src/note_file.rs '            body: Body::Fenced,' '            body: Body::Markdown,' \
   note_file::tests::a_note_is_kept_in_the_1x_form_with_the_seats_text_in_a_fence
# NF9 a title with nothing left loses the note
nf crates/aibd/src/note_file.rs '            title: title.as_deref().unwrap_or(NO_TITLE),' \
   '            title: title.as_deref().unwrap_or_default(),' \
   note_file::tests::a_note_always_has_a_title
# NF10 a uid in use in another folder is given out
ne crates/aibd/src/note_uids.rs "            } else if !name.starts_with('.') {" '            } else if name.is_empty() {'
# NF11 a brain with no 1.x id, or uids that cannot be read, loses the note
ne crates/aibd/src/brain_note.rs '                Err(why) => Err(*why),' '                Err(why) => return Err(why),'
# NF12 the note goes elsewhere than the one line says
ne crates/aibd/src/brain_note.rs '                Ok(f) => (crate::note_file::folders(&month), f, None),' \
   '                Ok(f) => (vec![month.clone()], f, None),'
# NF13 a new uid is of a time to come, so the next new note takes it too
nf crates/aibd/src/note_uids.rs '    i64::try_from(now).unwrap_or(0) - 1000' '    i64::try_from(now).unwrap_or(0) + 60_000' \
   merge_uids::tests::a_copy_never_takes_a_uid_of_the_time_to_come
# NF14 what 1.x lists is not looked at
nf crates/aibd/src/note_uids.rs '        r => out.index(&r.map_err(|_| UNREAD)?).map_err(|_| UNREAD)?,' \
   '        r => Uids::default().index(&r.map_err(|_| UNREAD)?).map_err(|_| UNREAD)?,' \
   note_uids::tests::what_the_library_uses_is_its_files_and_what_1x_lists
# NF15 what cannot be read counts as nothing in use
nf crates/aibd/src/note_uids.rs '        r => out.index(&r.map_err(|_| UNREAD)?).map_err(|_| UNREAD)?,' \
   '        r => out.index(&r.map_err(|_| UNREAD)?).unwrap_or_default(),' \
   merge_uids::tests::uids_in_use_that_cannot_be_read_stop_the_copy
