#!/usr/bin/env bash
# aib-knives: os=unix
# J1: the junction's reparse buffer (DESIGN-skill-manage-ebab8-1127 r1, 3e53b PRE-READ-skill-manage r1 §2).
# winlink::mount_point_buffer is plain Rust, tested on every platform; the knife must turn its test red.
set -eu
umask 022
# J1 the NT name loses its \??\ (Windows would not follow it)
python3 -I scripts/knife.py crates/aib-sys/src/winlink.rs \
  '    let mut sub = ascii16("\\??\\");' \
  '    let mut sub = ascii16("");' \
  --expect-fail winlink::tests::the_buffer_is_the_mount_point_layout \
  -- cargo test -p aib-sys --locked --lib winlink::tests::the_buffer_is_the_mount_point_layout
