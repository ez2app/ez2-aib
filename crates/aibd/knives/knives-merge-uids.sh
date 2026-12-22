#!/usr/bin/env bash
# aib-knives: os=unix
# MU: a brain merge leaves no two notes with one uid (crates/aibd/src/merge_uids.rs): the copy
# gets a uid nobody has, says whose copy it is, and its links go to the other copies; what has no
# uid is copied byte for byte. Each rule, broken, turns its own test red.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
mu() { python3 -I scripts/knife.py crates/aibd/src/merge_uids.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# MU0 the control: a comment changed, nothing may turn red
cargo run -q --locked -p aib-xtask -- knife-control --name MU0 \
  --mark crates/aibd/src/merge_uids.rs '/// New uids no note of the library has.' \
  --run 'test merge_uids::tests::a_merge_leaves_no_two_notes_with_one_uid=1' --tail aibd \
  -- cargo test -p aibd --locked --lib merge_uids::tests::a_merge_leaves_no_two_notes_with_one_uid
# MU1 the merge does not renumber
python3 -I scripts/knife.py crates/aibd/src/merge_notes.rs \
  '        crate::merge_uids::renumber(&staging, &mut files, library)?;' \
  '        crate::merge_uids::renumber(&staging, &mut files[..0], library)?;' \
  --expect-fail merge_uids::tests::a_merge_leaves_no_two_notes_with_one_uid \
  -- cargo test -p aibd --locked --lib merge_uids::tests::a_merge_leaves_no_two_notes_with_one_uid
# MU2 a uid the library has is given out
mu '            if self.taken.insert(uid.clone()) {' \
   '            if self.taken.insert(uid.clone()) || true {' \
   merge_uids::tests::a_new_uid_is_one_nobody_has_and_never_reads_as_a_number
# MU3 the copy does not say whose it is
mu '                out.push_str(&format!("duplicate_of: {old}{eol}"));' \
   '                let _ = (old, eol);' \
   merge_uids::tests::a_copy_says_whose_it_is_and_its_links_go_to_the_other_copies
# MU4 a site's address is moved like a note's link
mu '            .filter(|_| !target.contains("://"))' \
   '            .filter(|_| !target.contains(":///"))' \
   merge_uids::tests::a_head_keeps_its_line_ends_and_a_list_under_a_key_not_copied_goes_with_it
# MU5 the manifest keeps the old sha256, so an undo leaves the copy behind
mu '        *sha = crate::brain_note::sha_hex(new_text.as_bytes());' \
   '        let _ = &sha;' \
   merge_uids::tests::an_undo_still_takes_every_copy_back_and_a_second_merge_gets_uids_of_its_own
# MU6 the copy still claims to be the record
mu 'Some(_) if NOT_COPIED.contains(&key) => {}' \
   'Some(_) if NOT_COPIED.contains(&key) && false => {}' \
   merge_uids::tests::a_copy_says_whose_it_is_and_its_links_go_to_the_other_copies
