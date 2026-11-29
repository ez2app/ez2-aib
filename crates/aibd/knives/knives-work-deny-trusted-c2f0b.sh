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
# DT3 the open does not call it
it crates/aibd/src/seats.rs \
   '        if req.mode == "work" && !deny_trusted_in_work_settings(a, &data) {' \
   '        if req.mode == "work_knife" && !deny_trusted_in_work_settings(a, &data) {' \
   a_work_seat_starts_read_denied_aibds_trusted_folder_at_open_and_restart
# DT4 the restart does not call it
it crates/aibd/src/revive.rs \
   '        if mode == "work" && !crate::seats::deny_trusted_in_work_settings(&mut argv, &data) {' \
   '        if mode == "work_knife" && !crate::seats::deny_trusted_in_work_settings(&mut argv, &data) {' \
   a_work_seat_starts_read_denied_aibds_trusted_folder_at_open_and_restart
# DT5 the gate folded after it takes the sandbox's denyRead away
it crates/aibd/src/seats.rs \
   '    v["hooks"] = gate["hooks"].clone();' \
   '    v["hooks"] = gate["hooks"].clone(); v["sandbox"]["filesystem"]["denyRead"] = serde_json::json!(["/var/folders"]); // knife' \
   a_work_seat_starts_read_denied_aibds_trusted_folder_at_open_and_restart
