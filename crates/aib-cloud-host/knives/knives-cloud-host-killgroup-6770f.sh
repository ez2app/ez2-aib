#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# KG1-KG2 (6770f 11-29; 90856 NARROW-lin-90856-killprobe-procps, 3e53b H): a child's process group is ended by killpg(2)
# itself, never through the `kill` program (procps-ng's on Debian 12 read `-<id>` as an option and ended unrelated
# processes), and an id that is not one group's ends nothing. Each knife must turn the test red. Run from the repo root.
set -eo pipefail
set -eu
kg() { python3 -I scripts/knife.py crates/aib-cloud-host/src/probe.rs "$1" "$2" --expect-fail "probe::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "probe::tests::$3"; }
# KG1 the group is not ended
kg '        let _ = nix::sys::signal::killpg(group, nix::sys::signal::Signal::SIGKILL);' \
   '        let _ = nix::sys::signal::killpg(group, nix::sys::signal::Signal::SIGCONT); // knife' \
   a_group_is_ended_by_name_and_nothing_beside_it
# KG2 init's group may be named
kg '        .filter(|p| *p > 1)' \
   '        .filter(|p| *p > 0) // knife' \
   a_group_is_ended_by_name_and_nothing_beside_it
