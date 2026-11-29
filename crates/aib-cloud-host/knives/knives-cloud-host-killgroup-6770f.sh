#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# KG1 (6770f 11-29; 90856 NARROW-lin-90856-killprobe-procps): a process group is ended with `kill -KILL -- -<id>`. Without
# the `--`, procps-ng's kill (Debian 12) takes `-<id>` as an option and ends more than the group, the caller too: the whole
# test run of this crate died of it on Linux. The knife must turn the test red. Run from the repo root.
set -eo pipefail
set -eu
python3 -I scripts/knife.py crates/aib-cloud-host/src/probe.rs \
  '    ["-KILL".to_owned(), "--".to_owned(), format!("-{id}")]' \
  '    ["-KILL".to_owned(), "-KILL".to_owned(), format!("-{id}")] // knife' \
  --expect-fail probe::tests::a_group_is_ended_by_name_and_nothing_beside_it \
  -- cargo test -p aib-cloud-host --locked probe::tests::a_group_is_ended_by_name_and_nothing_beside_it
