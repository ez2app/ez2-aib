#!/usr/bin/env bash
# aib-knives: os=unix
# PK1–PK3 (08de5 11-28; Andy 19:58 on n=55, a swap wrote the 補登 away): at a preview's start the parent's
# programs come first, then the programs of the preview's own file whose names the parent has not; a name both
# have is the parent's; a preview file that does not load is replaced by the parent's policy alone.
# Each, broken, turns its own test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function: one wrapper per file and test target
pk() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" --expect-fail "preview::tests::$3" \
  -- cargo test -p aibd --locked --lib "preview::tests::$3"; }
# PK1 what the preview added is dropped at the swap (q and out's mut still used: -D warnings would fake the bite; 90856 11-28)
pk '                out.programs.push(q);' \
   '                let _ = q; out.programs.shrink_to_fit(); // knife' \
   a_swap_keeps_what_the_preview_added_after_the_parents_policy
# PK2 a name both have is taken from the preview's file too (the parent's no longer first and alone)
pk '            if !out.programs.iter().any(|x| x.name == q.name) {' \
   '            if !out.programs.iter().any(|x| x.name == q.name) || q.name == "claude" { // knife' \
   a_swap_keeps_what_the_preview_added_after_the_parents_policy
# PK3 a preview file that does not load is kept as it is
pk '    let mut out = p.clone();' \
   '    let mut out = p.clone(); if crate::allowlist::from_file(&data.join(crate::allowlist::DEFAULT_POLICY_FILE)).is_err() && data.join(crate::allowlist::DEFAULT_POLICY_FILE).exists() { return Ok(()); } // knife' \
   a_swap_keeps_what_the_preview_added_after_the_parents_policy
