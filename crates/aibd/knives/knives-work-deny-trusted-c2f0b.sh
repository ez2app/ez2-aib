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
