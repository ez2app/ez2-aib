#!/usr/bin/env bash
# aib-knives: os=any
# PF1 (001c4 12-11): writes of one private file wait for each other. Broken, its test turns red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# PF1 nobody waits (red on a_write_lost_its_temp_file)
python3 -I scripts/knife.py crates/aibd/src/platform/mod.rs '    let _one = PRIVATE_WRITE.lock().unwrap_or_else(|e| e.into_inner());' '    drop(PRIVATE_WRITE.lock().unwrap_or_else(|e| e.into_inner()));' --expect-fail platform::tests::writers_of_one_private_file_do_not_take_each_others_temp_file \
  -- cargo test -p aibd --locked --lib platform::tests::writers_of_one_private_file_do_not_take_each_others_temp_file
