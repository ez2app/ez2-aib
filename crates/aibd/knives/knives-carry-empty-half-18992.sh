#!/usr/bin/env bash
# aib-knives: os=unix
# XH1–XH8 (dev_flow_carry.rs; 18992 12-18; 9ad07 q_27d488e9, 001c4 RCPT-carry-746-001c4-pro13): git
# 2.39.5 stopped by an index lock leaves carry's merge marks with nothing merged. carry takes that
# back by itself only when the merge is its own (MERGE_HEAD, MERGE_MSG), HEAD has not moved and
# nothing is changed or added; in every other case it still refuses. The test plants the state, so
# it runs on any git. 9ad07 on ef765dabb: never under another git's index lock, everything looked at
# again right before, MERGE_HEAD first. Each condition, broken, turns the test red. Run from the
# repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xh() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_carry.rs "$1" "$2" --expect-fail an_empty_half_merge_of_old_git_is_taken_back_only_when_it_is_ours_and_clean \
        -- cargo test -p aibd --locked --lib dev_flow_carry::tests::an_empty_half_merge_of_old_git_is_taken_back_only_when_it_is_ours_and_clean; }
# XH1 another head's merge is taken back
xh '    let ours = read("MERGE_HEAD").trim() == main && read("MERGE_MSG").starts_with(&words(main));' \
   '    let ours = !read("MERGE_HEAD").trim().is_empty() && read("MERGE_MSG").starts_with(&words(main));'
# XH2 another merge's words are taken back
xh '    let ours = read("MERGE_HEAD").trim() == main && read("MERGE_MSG").starts_with(&words(main));' \
   '    let ours = read("MERGE_HEAD").trim() == main && !read("MERGE_MSG").is_empty();'
# XH3 a HEAD that moved since the merge began is taken back
xh '    if orig.trim() != head {' '    if orig.trim().is_empty() && head.is_empty() {'
# XH4 a file put there is taken back with it
xh '    if !untracked && files_clean && !as_put && empty_half(new, hooks)? {' \
   '    if (untracked || files_clean) && !as_put && empty_half(new, hooks)? {'
# XH5 an index that holds more than HEAD is taken back
xh '        &["diff-index", "--cached", "--quiet", "--no-ext-diff", "HEAD"],' \
   '        &["rev-parse", "--quiet", "--verify", "HEAD"],'
xh2() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_carry.rs "$1" "$2" --expect-fail the_empty_half_is_looked_at_again_and_merge_head_goes_first \
        -- cargo test -p aibd --locked --lib dev_flow_carry::tests::the_empty_half_is_looked_at_again_and_merge_head_goes_first; }
# XH6 (9ad07) the marks are taken under another git's index lock
xh '    if std::fs::symlink_metadata(new.join(".git").join("index.lock")).is_ok() {' \
   '    if std::fs::symlink_metadata(new.join(".git").join("index.lock")).is_ok() && new.as_os_str().is_empty() {'
# XH7 (9ad07) the marks go on the first look alone
xh2 '    if !still {' '    if !still && again.as_put {'
# XH8 (9ad07) MERGE_HEAD goes last: a stop halfway leaves a merge with its words gone
xh2 '    for f in ["MERGE_HEAD", "MERGE_MSG", "MERGE_MODE"] {' '    for f in ["MERGE_MSG", "MERGE_MODE", "MERGE_HEAD"] {'
