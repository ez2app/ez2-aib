#!/usr/bin/env bash
# aib-knives: os=unix
# aibd raises its own soft limit of open files at its start (crates/aibd/src/open_files.rs): a Mac's
# launchd job starts with 256. Each rule broken turns its test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# OFL1 (the limit is not raised at the start)
python3 -I scripts/knife.py crates/aibd/src/server.rs \
  '    crate::open_files::at_start();' \
  '' \
  --expect-fail 'an_aibd_started_with_256_open_files_answers_with_more_than_that_open' \
  -- cargo test -p aibd --locked --test open_files
# OFL2 (the hard limit is not kept)
python3 -I scripts/knife.py crates/aibd/src/open_files.rs \
  '    let to = WANTED.min(hard);' \
  '    let to = WANTED.max(hard);' \
  --expect-fail 'open_files::tests::a_low_limit_goes_up_inside_the_hard_one_and_no_limit_goes_down' \
  -- cargo test -p aibd --locked --lib 'open_files::tests::a_low_limit_goes_up_inside_the_hard_one_and_no_limit_goes_down'
# OFL3 (a higher limit is lowered)
python3 -I scripts/knife.py crates/aibd/src/open_files.rs \
  '    (to > soft).then_some(to)' \
  '    (to != soft).then_some(to)' \
  --expect-fail 'open_files::tests::a_low_limit_goes_up_inside_the_hard_one_and_no_limit_goes_down' \
  -- cargo test -p aibd --locked --lib 'open_files::tests::a_low_limit_goes_up_inside_the_hard_one_and_no_limit_goes_down'
# OFL0 control: a word after a comment changes nothing; the test stays green
cargo run -q --locked -p aib-xtask -- knife-control --name OFL0 \
  --mark crates/aibd/src/open_files.rs "/// Raises this process's soft limit to [\`target\`]: the soft limit as it is afterwards, or why it" \
  --named 'open_files::tests::a_low_limit_goes_up_inside_the_hard_one_and_no_limit_goes_down' \
  -- cargo test -p aibd --locked --lib 'open_files::tests::a_low_limit_goes_up_inside_the_hard_one_and_no_limit_goes_down'
