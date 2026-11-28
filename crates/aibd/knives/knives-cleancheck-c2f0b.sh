#!/usr/bin/env bash
# aib-knives: os=unix
# GC1–GC10 乾淨安裝驗收的兩支 aibd 指令(DESIGN-clean-check-aibd-cmds-c2f0b-1128 r0 §B §G;3e53b
# PRE-READ-clean-check-aibd-cmds-3e53b-1128):刪測試配對金鑰只認測試夾(不是預設夾、明講兩次、有標記、
# 沒在跑、不冒用正式那把的名稱、刪完再找一次),setup --status 不把別人的 Run 值當成我們的。
# Every knife keeps the code warning-free (RUSTFLAGS -D warnings): it still uses each name, with a wrong value.
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
cc() { python3 -I scripts/knife.py crates/aibd/src/clean_check.rs "$1" "$2" --expect-fail "clean_check::tests::$3" \
        -- cargo test -p aibd --locked --lib "clean_check::tests::$3" || fail=1; }
# GC1 the default folder (or a folder in it, or above it) is taken as a test folder
cc '        if within(&here, &def) || within(&def, &here) {' '        if within(&here, &def) && within(&def, &here) && here.as_os_str().is_empty() {' the_default_folder_is_never_a_test_folder
# GC2 --test-dir alone is enough (AIBD_DATA_DIR not checked)
cc '    if !env.as_deref().is_some_and(|e| same(e, &here)) {' '    if env.as_deref().is_some_and(|e| same(e, &here) && e.as_os_str().is_empty()) {' the_folder_must_be_named_twice
# GC3 a marker with no run id counts
cc '            .is_some_and(|rid| !rid.trim().is_empty())' '            .is_some_and(|rid| rid.len() < usize::MAX)' no_marker_no_removal
# GC4 the key of a folder an aibd still runs on is removed
cc '    if ops.running(&here) {' '    if ops.running(&here) && here.as_os_str().is_empty() {' a_running_aibd_keeps_its_key
# GC5 (§G L1) a test key.blob carrying the real key's name deletes the real key
cc '        if ops.key_blob(def).is_ok_and(|real| real == blob) {' '        if ops.key_blob(def).is_ok_and(|real| real == blob && real.is_empty()) {' a_test_key_named_like_the_real_one_is_refused
# GC6 a key still there after the delete is taken as gone
cc '        if ops.key_still_there(&blob) {' '        if ops.key_still_there(&blob) && blob.is_empty() {' a_key_still_there_after_delete_is_a_failure
# GC7 somebody else's Run value is said to be ours
cc '            Some(v) if v == ours => Held::Ours,' '            Some(v) if !v.is_empty() || v == ours => Held::Ours,' a_run_value_not_ours_is_said_so
# GC8 a Windows key name aibd never makes is deleted
cc '    if windows && !key_name_ok(&blob) {' '    if windows && !key_name_ok(&blob) && blob.is_empty() {' a_test_key_named_like_the_real_one_is_refused
# GC9 (3e53b REVIEW L2) no known default folder: the removal goes on anyway
cc '    let default = default.ok_or(Refused::DefaultUnknown)?;' '    let default = default.unwrap_or(Path::new("/"));' no_known_default_folder_no_removal
# GC10 (3e53b REVIEW L1) the folder kept away from follows $HOME, which the check swaps
cc '        account_home.map(|h| h.join("Library/Application Support/app.Ez2.AIB"))' '        platform_default.or(account_home.map(|h| h.join("Library/Application Support/app.Ez2.AIB")))' the_folder_kept_away_from_is_the_accounts_own_not_homes
exit "$fail"
