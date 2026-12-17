#!/usr/bin/env bash
# aib-knives: os=unix   # KL1's test runs sh -c (cfg(unix)); KL2's runs anywhere
# #25 (001c4 12-17): a run's resume switches (AIB_KNIFE_LEDGER_FILE …) are kept from a knife's
# command, so aib-knife's own tests under a knife never write into the run's ledger.
# Each knife must turn its own test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py crates/aib-knife/src/runner.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib "runner::tests::$3"; }
# KL1 the switches are listed but no longer emptied for the command
kl '        .map(|k| (OsString::from(k), OsString::new()))' \
   '        .filter(|_| false).map(|k| (OsString::from(k), OsString::new())) // knife' \
  a_knifes_command_sees_the_resume_switches_empty
# KL2 one switch resume reads is left off the list
kl '    "AIB_KNIFE_RUN_ID",' '    "AIB_KNIFE_RUN_ID_NOT", // knife' \
  every_resume_switch_is_kept_from_a_knifes_command
