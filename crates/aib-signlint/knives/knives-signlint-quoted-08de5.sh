#!/usr/bin/env bash
# aib-knives: os=any
# SQ1–SQ4 (08de5 12-06, c2f0b / f163c 21:4x): a command name in quotes or after a backslash is the
# command bash runs, for S2 and T1 alike. Each knife must turn its test red. Run from the repo root.
set -eu
sq() { python3 -I scripts/knife.py crates/aib-signlint/src/lib.rs "$1" "$2" \
  --expect-fail "$3" \
  -- cargo test -p aib-signlint --locked --test signlint "$3"; }
# SQ1 the command name is taken as spelled ('cp' is not cp)
sq '        let w = plain_word(w);' '        let w = w.clone();' s2_a_quoted_command_name_is_still_the_command
# SQ2 single-quoted name characters are masked again ('cp' reads as ____)
sq "                    } else if c.is_alphanumeric() || \"/._+-\".contains(c) {" "                    } else if false && (c.is_alphanumeric() || \"/._+-\".contains(c)) {" \
   s2_a_quoted_command_name_is_still_the_command
# SQ3 a backslashed name is masked again (\cp reads as __p)
sq '                            if n.is_alphanumeric() {' '                            if false && n.is_alphanumeric() {' s2_a_quoted_command_name_is_still_the_command
# SQ4 T1 reads its words as spelled ('ssh' to a gate host passes)
python3 -I scripts/knife.py crates/aib-signlint/src/ticket.rs '            .map(crate::plain_word)' '            .map(str::to_owned)' \
  --expect-fail t1_a_quoted_ssh_to_a_gate_host_is_a_plain_ssh \
  -- cargo test -p aib-signlint --locked --test signlint t1_a_quoted_ssh_to_a_gate_host_is_a_plain_ssh
