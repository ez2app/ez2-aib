#!/usr/bin/env bash
# aib-knives: os=any
# MU1-MU4 (6770f 11-29; 3e53b REVIEW-mback62-sec 41f19115 L1): a batch the last aibd left `undoing` is handed back as
# `partial_undo` when aibd starts, only those, and aibd does it where it opens the store. Each knife, put in, must turn
# the test red. Run from the repo root.
set -eo pipefail
set -eu
mu() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "merge_acts::tests::a_batch_the_last_aibd_left_undoing_is_handed_back_at_start" \
         -- cargo test -p aibd --locked --lib "merge_acts::tests::a_batch_the_last_aibd_left_undoing_is_handed_back_at_start"; }
# MU1 nothing is handed back
mu crates/aibd/src/merge_acts.rs \
   '        .filter(|b| leave_undoing(db, &b.batch_id))' \
   '        .filter(|b| !b.batch_id.is_empty()) // knife'
# MU2 the batches looked for are not the held ones
mu crates/aibd/src/merge_acts.rs \
   '    let held = db.merge_batches(Some("undoing"), HAND_BACK_MAX)?;' \
   '    let held = db.merge_batches(Some("undone"), HAND_BACK_MAX)?; // knife'
# MU3 aibd does not do it at start
mu crates/aibd/src/server.rs \
   '        match crate::merge_acts::hand_back_at_start(&db) {' \
   '        match Ok::<usize, aib_store::StoreError>(0) { // knife'
# MU4 a lock that could not be taken no longer stops the start (3e53b N1: the hand-back is only safe under the lock)
mu crates/aibd/src/server.rs \
   '    let _lock = instance_lock_waiting(&run_dir.join("aibd.lock")).await?;' \
   '    let _lock = instance_lock_waiting(&run_dir.join("aibd.lock")).await.ok(); // knife'
