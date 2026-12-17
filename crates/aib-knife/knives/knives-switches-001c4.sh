#!/usr/bin/env bash
# aib-knives: os=unix   # the test runs sh -c and the env-drop on Windows is not_yet_windows_verified
# #31 + #24 (001c4 12-17): the run's own AIB_KNIFE_* switches are kept from a knife's command, by prefix,
# so aib-knife's own tests under a knife never write into the run's ledger. Each knife must turn
# its own test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
T=a_knifes_command_never_sees_the_runs_own_switches_on_or_off
# KL1 the runner no longer asks for the prefix to be dropped
python3 -I scripts/knife.py crates/aib-knife/src/runner.rs '        Some(KEPT_FROM_KNIVES),' \
  '        Some(KEPT_FROM_KNIVES).filter(|_| false), // knife' \
  --expect-fail "$T" -- cargo test -p aib-knife --locked --test switches
# KL2 the drop is asked but the Unix side removes nothing
python3 -I scripts/knife.py crates/aib-sys/src/run_group.rs '            cmd.env_remove(k);' \
  '            let _ = k; // knife' \
  --expect-fail "$T" -- cargo test -p aib-knife --locked --test switches
# KL3 the names are matched on the whole name, not the prefix
python3 -I scripts/knife.py crates/aib-sys/src/run_group.rs '        .filter(|k| k.to_str().is_some_and(|n| up(n).starts_with(&p)))' \
  '        .filter(|k| k.to_str().is_some_and(|n| up(n) == p)) // knife' \
  --expect-fail only_the_names_with_the_prefix_are_dropped -- cargo test -p aib-sys --locked --lib run_group::tests::only_the_names_with_the_prefix_are_dropped
# --- #24 / afb95 N3: a root from a commit has the commit's index and no template hooks
R=a_root_from_a_commit_lists_its_files_and_has_no_hooks
# KG1 no read-tree: ls-files answers nothing
python3 -I scripts/knife.py crates/aib-knife/src/runner.rs '            .args(["read-tree", "--end-of-options", sha]),' \
  '            .args(["rev-parse", "--end-of-options", sha]), // knife' \
  --expect-fail "$R" -- cargo test -p aib-knife --locked --lib "runner::tests::$R"
# KG2 git init copies the default template (its hooks) in
python3 -I scripts/knife.py crates/aib-knife/src/runner.rs '        clean_git().args(["init", "-q", "--template="]).arg(root),' \
  '        std::process::Command::new("git").args(["init", "-q"]).arg(root), // knife' \
  --expect-fail "$R" -- cargo test -p aib-knife --locked --lib "runner::tests::$R"
