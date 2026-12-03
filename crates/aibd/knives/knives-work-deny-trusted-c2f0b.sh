#!/usr/bin/env bash
# aib-knives: os=unix
# 3e53b 11-29 15:33 (host-seat three hands 1c): a work seat's sandbox read-denies aibd's own trusted/ by name.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
dt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
# DT1 the folder is not added to denyRead
dt crates/aibd/src/seats.rs \
   '    deny.push(serde_json::Value::String(trusted.to_owned()));' \
   '    let _ = (deny, trusted); // knife' \
   a_work_seat_is_read_denied_aibds_trusted_folder
# DT2 the wrong folder is denied
dt crates/aibd/src/seats.rs \
   '    let trusted = std::path::Path::new(data_dir).join("trusted");' \
   '    let trusted = std::path::Path::new(data_dir).join("trusted-knife");' \
   a_work_seat_is_read_denied_aibds_trusted_folder
it() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test work_deny_trusted "$4"; }
# DT3 / DT4: since the closed list (08de5 c55496173c) also names trusted/, turning off the
# trusted-only call leaves trusted/ denied and the end-to-end test green (lin-macmini receipt
# 11-30 18:4x: DT3 MISSES). End to end, the open and the restart now lose the closed list;
# the trusted-only function itself is DT1 / DT2.
# DT3 the open does not add the closed list
it crates/aibd/src/seats.rs \
   '            if !deny_rest_in_work_settings(a, data, &cwd) {' \
   '            if !(true || deny_rest_in_work_settings(a, data, &cwd)) { // knife' \
   a_work_seat_starts_read_denied_aibds_trusted_folder_at_open_and_restart
# DT4 the restart does not add the closed list
it crates/aibd/src/revive.rs \
   '            && !crate::seats::deny_rest_in_work_settings(&mut argv, &data, &meta.cwd)' \
   '            && !(true || crate::seats::deny_rest_in_work_settings(&mut argv, &data, &meta.cwd))' \
   a_work_seat_starts_read_denied_aibds_trusted_folder_at_open_and_restart
# DT5 the gate folded after it takes the sandbox's denyRead away
it crates/aibd/src/seats.rs \
   '    v["hooks"] = gate["hooks"].clone();' \
   '    v["hooks"] = gate["hooks"].clone(); v["sandbox"]["filesystem"]["denyRead"] = serde_json::json!(["/var/folders"]); // knife' \
   a_work_seat_starts_read_denied_aibds_trusted_folder_at_open_and_restart
# The closed list (08de5 11-29, 3e53b PRE-READ-work-sandbox r3; stacked on c2f0b's trusted/).
# DT6 another seat's folder (a sibling on the way down) is not denied
dt crates/aibd/src/seats.rs \
   '                out.insert(p.to_str()?.to_owned());' \
   '                let _ = p.to_str()?; // knife' \
   a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# DT7 the names that may not be there yet (sites, previews, ...) and the account's key folders are not denied
dt crates/aibd/src/seats.rs \
   '        if !above_or_self(&p) {' \
   '        if false && !above_or_self(&p) { // knife' \
   a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# DT8 the seat's own folder is denied (the seat could not read its own work)
dt crates/aibd/src/seats.rs \
   '            if p == cwd {' \
   '            if false && p == cwd { // knife' \
   a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# DT9 a folder that cannot be listed still gives a list (the seat opens with less denied)
dt crates/aibd/src/seats.rs \
   '        for name in list(&level)? {' \
   '        for name in list(&level).unwrap_or_default() { // knife' \
   a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# DT10 a path added a second time is there twice, or an earlier one is dropped
dt crates/aibd/src/seats.rs \
   '        if !deny.iter().any(|d| d.as_str() == Some(p.as_str())) {' \
   '        if true { // knife' \
   the_denied_paths_and_the_gate_hooks_do_not_take_each_others_place
# DT11 the open of a work seat goes on when the list was not added
dt crates/aibd/src/seats.rs \
   '            if !deny_rest_in_work_settings(a, data, &cwd) {' \
   '            if false && !deny_rest_in_work_settings(a, data, &cwd) { // knife' \
   a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# DT12 a restart of a work seat goes on when the list was not added (3e53b REVIEW-denyall L3)
dt crates/aibd/src/revive.rs \
   '            && !crate::seats::deny_rest_in_work_settings(&mut argv, &data, &meta.cwd)' \
   '            && !crate::seats::deny_rest_in_work_settings(&mut argv, &data, &meta.cwd) && false' \
   a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# DT13 a seat folder that cannot be resolved is used as written and the seat opens (3e53b REVIEW-denyall N3)
dt crates/aibd/src/seats.rs \
   $'    // REVIEW-denyall N3)\n    let (Ok(data_real), Ok(cwd_real)) =\n        (std::fs::canonicalize(data_dir), std::fs::canonicalize(cwd))' \
   $'    // REVIEW-denyall N3)\n    let (Ok(data_real), Ok(cwd_real)) =\n        (std::fs::canonicalize(data_dir), std::fs::canonicalize(cwd).or_else(|_| Ok::<_, std::io::Error>(std::path::PathBuf::from(cwd)))) // knife' \
   a_work_seat_whose_folder_cannot_be_resolved_is_not_opened
