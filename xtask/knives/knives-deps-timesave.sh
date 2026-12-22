#!/usr/bin/env bash
# aib-xtask deps: the four time-saving plugins depend on their interface only (DESIGN-four-plugins-delta-1222-r3 §2).
# Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kd() { python3 -I scripts/knife.py xtask/src/deps.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "$3"; }
# TD1 a plugin may depend on the base
kd '            if d["kind"] != "dev" && !own.contains(&name) {' '            if d["kind"] == "build" && !own.contains(&name) { // knife' \
   the_time_saving_plugins_depend_on_their_interface_only
# TD2 their tests may not run them with the base
kd '            if d["kind"] != "dev" && !own.contains(&name) {' '            if !own.contains(&name) { // knife' \
   the_time_saving_plugins_depend_on_their_interface_only
