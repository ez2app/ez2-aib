#!/usr/bin/env bash
# aib-knives: os=unix   # both tests are cfg(unix): read-only folders and links are made with unix calls
# aib-knife temp root cleanup (r45, 001c4 12-17, 9ad07 q_341ba231 ③): before the engine removes its
# own temp root it gives the owner write back on everything inside, never following a link, so a
# test's read-only folder no longer leaves ~9 GB behind; a link to a folder outside keeps that
# folder's mode. Each knife breaks one of those and must turn its own test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
tc() { python3 -I scripts/knife.py crates/aib-knife/src/runner.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib "runner::tests::$3"; }
# TC0 control: a comment changes, both tests stay green
cargo run -q --locked -p aib-xtask -- knife-control --name TC0 \
  --mark crates/aib-knife/src/runner.rs '/// A root a test left read-only folders in is still removed whole (9ad07 12-17 ①).' \
  --run 'test runner::tests::temp_root_=2' \
  -- cargo test -p aib-knife --locked --lib runner::tests::temp_root_
# TC1 the root is removed without giving write back first: a read-only folder stops the removal
tc '            make_writable(&self.path);' \
   '            make_writable(&self.path.join("not-there")); // knife' \
  temp_root_with_read_only_folders_is_removed_whole
# TC2 the walk follows a link: the folder outside the root changes mode (metadata instead of
# symlink_metadata; skipping the link alone is not a knife: a link's own mode already has u+w,
# so nothing was written through it -- 12-18 first try SURVIVED for that reason)
tc '        let Ok(md) = fs::symlink_metadata(&p) else {' \
   '        let Ok(md) = fs::metadata(&p) else { // knife' \
  temp_root_link_out_is_not_followed
