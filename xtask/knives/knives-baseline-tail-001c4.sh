#!/usr/bin/env bash
# aib-xtask knife-baseline red tail knives KBT1-KBT6 (001c4 12-16; 9ad07: a red baseline must show its output's last lines,
# the 3cbb page_static red said only "rc 101" and its cause could not be read). Each knife must turn its own test red.
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh). Run from the repo root.
#
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kt() { python3 -I scripts/knife.py xtask/src/knife_baseline.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "knife_baseline::tests::$3"; }
# KBT1 a red command's tail is not printed
kt '                for t in &tail {' \
   '                for t in tail.iter().take(0) { // knife' \
   a_red_command_shows_why_under_it_and_a_green_one_does_not
# KBT2 a green command prints a tail line too
kt '                let _ = writeln!(out, "KNIFE-BASELINE green {line}");' \
   '                let _ = writeln!(out, "KNIFE-BASELINE green {line}\nKNIFE-BASELINE tail | {}", tail.len()); // knife' \
   a_red_command_shows_why_under_it_and_a_green_one_does_not
# KBT3 the tail is 300 lines, not 30
kt 'pub const RED_TAIL: usize = 30;' \
   'pub const RED_TAIL: usize = 300; // knife' \
   a_red_commands_last_lines_are_kept_to_read
# KBT4 the tail starts at the first line, not 30 from the end
kt '    let from = lines.len().saturating_sub(RED_TAIL);' \
   '    let from = lines.len().saturating_sub(lines.len().max(RED_TAIL)); // knife' \
   a_red_commands_last_lines_are_kept_to_read
# KBT5 a long line is printed whole
kt '            let cut: String = l.chars().take(RED_TAIL_WIDTH).collect();' \
   '            let cut: String = l.chars().take(RED_TAIL_WIDTH + 1000).collect(); // knife' \
   a_red_commands_last_lines_are_kept_to_read
# KBT6 no output kept says nothing
kt '        return vec!["KNIFE-BASELINE tail | (no output kept)".to_string()];' \
   '        return Vec::new(); // knife' \
   a_red_commands_last_lines_are_kept_to_read
# KBT0 the control: a change to a comment only leaves both tests green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name KBT0 \
  --mark xtask/src/knife_baseline.rs '/// A tail line is cut to this many characters (a built page file can be one long line).' \
  --named knife_baseline::tests::a_red_commands_last_lines_are_kept_to_read \
  --named knife_baseline::tests::a_red_command_shows_why_under_it_and_a_green_one_does_not \
  -- cargo test -p aib-xtask --locked knife_baseline::tests::a_red_
echo "KNIVES-OK baseline-tail 6"
