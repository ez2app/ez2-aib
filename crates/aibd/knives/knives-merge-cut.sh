#!/usr/bin/env bash
# aib-knives: os=unix
# MC: a merge whose aibd was ended midway (crates/aibd/src/merge_cut.rs) is said so after the next
# start and one undo puts everything back. Each rule, broken, turns its own test red.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
mo() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_merge_cut_midway_is_said_so_after_a_restart_and_can_be_undone_whole \
        -- cargo test -p aibd --locked --test merge_cut_owner a_merge_cut_midway_is_said_so_after_a_restart_and_can_be_undone_whole; }
mu() { python3 -I scripts/knife.py crates/aibd/src/merge_cut.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# MC0 the control: a comment changed, nothing may turn red
cargo run -q --locked -p aib-xtask -- knife-control --name MC0 \
  --mark crates/aibd/src/merge_cut.rs '/// The hidden folder a step'"'"'s copy is made in, inside the kept brain.' \
  --run 'test merge_cut::tests::a_cut_batch_gets_one_mark_even_when_the_start_itself_was_cut=1' --tail aibd \
  -- cargo test -p aibd --locked --lib merge_cut::tests::a_cut_batch_gets_one_mark_even_when_the_start_itself_was_cut
# MC1 a batch found running at the start stays so for good
mo crates/aibd/src/merge_acts.rs \
  '        .filter(|b| merge_cut::hand_back(db, &b.batch_id))' \
  '        .filter(|b| b.batch_id.is_empty())'
# MC2 the half copy stays in the kept brain
mo crates/aibd/src/merge_cut.rs \
  '    if merge_notes::remove_staging(&keep, hidden) {' \
  '    if !hidden.is_empty() {'
# MC3 an archiving made by hand since is ended by the undo
mo crates/aibd/src/merge_acts.rs \
  '                    .is_some_and(|a| a.batch_id.as_deref() == Some(batch_id));' \
  '                    .is_some_and(|a| a.batch_id.as_deref() != Some("none"));'
# MC4 the page is not told it stopped midway
mo crates/aibd/src/merge_acts.rs \
  '                row["stopped_midway"] = json!(true);' \
  '                row["stopped_midway"] = json!(null);'
# MC5 marked at every start
mu '    if !steps.iter().any(|s| s.op == OP) {' \
   '    if !steps.is_empty() {' \
   merge_cut::tests::a_cut_batch_gets_one_mark_even_when_the_start_itself_was_cut
# MC6 a step that does not say where its copy is counts as undone
mu 'return Pending::Unknown; // an older aibd' \
   'return Pending::Took(TookBack::default()); // an older aibd' \
   merge_cut::tests::a_pending_copy_is_taken_back_from_what_it_left_and_never_guessed
# MC7 any folder a step names is removed
python3 -I scripts/knife.py crates/aibd/src/merge_notes.rs \
  '    if !hidden.starts_with(STAGING) || !piece_ok(hidden) {' \
  '    if !piece_ok(hidden) {' \
  --expect-fail merge_cut::tests::a_pending_copy_is_taken_back_from_what_it_left_and_never_guessed \
  -- cargo test -p aibd --locked --lib merge_cut::tests::a_pending_copy_is_taken_back_from_what_it_left_and_never_guessed
mn() { python3 -I scripts/knife.py crates/aibd/src/merge_notes.rs "$1" "$2" --expect-fail merge_cut::tests::a_copy_cut_between_its_manifest_and_its_rename_is_taken_back \
        -- cargo test -p aibd --locked --lib merge_cut::tests::a_copy_cut_between_its_manifest_and_its_rename_is_taken_back; }
# MC8 the rename comes before the manifest
mn '        let put = named(&name)' \
   '        let _ = std::fs::rename(staging, &at); let put = named(&name)'
# MC9 the hidden folder is not the one the step names
mn '    let staging = k.join(hidden);' \
   '    let staging = k.join(format!("{hidden}x"));'
# MC10 the manifest is not there before the rename
mu '        merge_notes::write_manifest(manifest, route, c)?;' \
   '        let _ = (manifest, route, c);' \
   merge_cut::tests::a_copy_cut_between_its_manifest_and_its_rename_is_taken_back
# MC11 a copy no manifest lists is passed over
mu '            if left && !hidden_there {' \
   '            if left && hidden_there {' \
   merge_cut::tests::a_pending_copy_is_taken_back_from_what_it_left_and_never_guessed
# MC12 a note may be written between the copy and the archive
python3 -I scripts/knife.py crates/aibd/src/merge_acts.rs \
  '    let _notes = (kind == "brain").then(crate::brain_note::hold);' \
  '    let _notes = (kind == "none").then(crate::brain_note::hold);' \
  --expect-fail merge_cut::tests::notes_wait_while_a_brain_is_copied_and_archived \
  -- cargo test -p aibd --locked --lib merge_cut::tests::notes_wait_while_a_brain_is_copied_and_archived
