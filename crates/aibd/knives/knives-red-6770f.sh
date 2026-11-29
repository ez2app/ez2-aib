#!/usr/bin/env bash
# aib-knives: os=unix   # the scan / move tests are cfg(unix)
# CR1 CR3 CR4 CR5 CR7 CR10 (6770f DESIGN-cleanlog-6770f-1128 r3 / r4 補; 3e53b PRE-READ-red-delete-3e53b-1128):
# clean_apply_red takes ids and the ticket only and at most five; a red ask with any other level is refused
# whole; it is its own operation and binds the risk text; a VM image is not picked or moved while its app runs
# or when processes cannot be read; an item changed since the scan is left; the movies folder is not red.
# CR2 (no fingerprint-only ticket) is in knives-typed-owner-6770f.sh. Broken, each turns its test red and
# still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
cr() { python3 -I scripts/knife.py crates/aibd/src/disk_clean_red.rs "$1" "$2" --expect-fail "disk_clean_red::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean_red::tests::$3"; }
# CR1 a typed word / phrase / path / level from the page is taken
cr '        .any(|k| !matches!(k.as_str(), "type" | "ids" | "ticket"))' '        .any(|k| !matches!(k.as_str(), "type" | "ids" | "ticket") && false) // knife' the_red_clean_takes_ids_only_and_at_most_five
# CR10 more than five red items in one ask
cr '    if ids.len() > RED_MAX {' '    if ids.len() > RED_MAX + 1 { // knife' the_red_clean_takes_ids_only_and_at_most_five
# CR3 a green / blue / orange id rides along with the red ones
cr '        if others.contains(id) || !red.rows.iter().any(|(r, _)| r == id) {' '        if (others.contains(id) || !red.rows.iter().any(|(r, _)| r == id)) && false { // knife' a_red_ask_with_any_other_level_is_refused_whole
# CR4 the red ask is the green batch's operation (its ticket opens a red clean)
# (11-28 22:3x: the constant made equal to OP_APPLY left an unreachable match arm in owner_ok, a build error
# under -D warnings and no test failing: 90856 b1r CR4 rc=101 failed=[]; the ask is mutated instead)
cr '        operation: OP_APPLY_RED,' '        operation: dc::OP_APPLY, // knife' the_red_ask_is_its_own_operation_and_binds_the_risk_text
# the fingerprint does not bind the risk text the window showed
cr '            "body_sha256": crate::owner_ok::params_sha256(body.as_bytes()),' '            "body_sha256": crate::owner_ok::params_sha256(b""), // knife' the_red_ask_is_its_own_operation_and_binds_the_risk_text
# CR5 (M3) a VM image is picked and moved while its app runs
cr '    if app.is_some_and(|a| dc::app_running(procs, app_names(a))) {' '    if app.is_some_and(|a| dc::app_running(procs, app_names(a))) && false { // knife' a_vm_image_is_not_picked_or_moved_while_its_app_runs
# OrbStack's helper processes are not its app
cr '        "orbstack" => &["OrbStack", "OrbStack Helper", "vmgr"],' '        "orbstack" => &["OrbStack"], // knife' a_vm_image_is_not_picked_or_moved_while_its_app_runs
# processes that cannot be read are taken as none running
cr '        return Some("procs_unreadable");' '        return None; // knife' a_vm_image_is_not_picked_or_moved_while_its_app_runs
# CR7 an item whose size changed since the scan is moved
cr '        if !got.complete || got.bytes != row.bytes {' '        if !got.complete { // knife' a_red_item_changed_since_the_scan_is_left_and_the_same_one_is_trashed
# the trash record does not say level 4
cr '            "level": RED, "confirmed": "typed+fingerprint",' '            "level": 3, "confirmed": "typed+fingerprint", // knife' a_red_item_changed_since_the_scan_is_left_and_the_same_one_is_trashed
# the movies folder (the system's) is red and moved whole
cr '    ["vm_image", "backup"]' '    ["vm_image", "backup", "video"] // knife' red_rows_are_aibd_s_own_with_its_risk_words
# a user folder page or a carried pairing sends a red delete
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            let red_not_from_this_page = held_as_user_page(&page).await || page.carried;' \
  '            let red_not_from_this_page = held_as_user_page(&page).await || page.carried && false; // knife' \
  --expect-fail seat_input::tests::red_deletes_come_from_the_built_in_page_in_this_pairing_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::red_deletes_come_from_the_built_in_page_in_this_pairing_only
# 3e53b REVIEW-reddelete L1: the owner's empty deletes red items with one fingerprint
python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs \
  '        .is_some_and(|v| v["level"] == crate::disk_clean_red::RED)' \
  '        .is_some_and(|v| v["level"] == crate::disk_clean_red::RED && false) // knife' \
  --expect-fail disk_clean_red::tests::a_red_item_changed_since_the_scan_is_left_and_the_same_one_is_trashed \
  -- cargo test -p aibd --locked --lib disk_clean_red::tests::a_red_item_changed_since_the_scan_is_left_and_the_same_one_is_trashed
