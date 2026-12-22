#!/usr/bin/env bash
# aib-xtask knife-count knives KC1-KC20 (18992 12-13, DESIGN-knife-count r3 §4): which knives of a file a system runs is
# read off the file for the system asked for; what is not read is said, never guessed. Each turns its own test red.
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh). Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kh() { python3 -I scripts/knife.py xtask/src/knife_here.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "knife_here::tests::$3"; }
# KC1 `!=` is read as `=`
kh '            Some(is) => Some(Ok((is == same, "fi", rest))),' \
   '            Some(is) => Some(Ok((is == same || !same, "fi", rest))),' \
   uname_is_the_one_asked_for
# KC2 the lines after `else` are not run anywhere
kh '                    *runs = !*runs;' '                    *runs = false;' \
   uname_is_the_one_asked_for
# KC3 a file that leaves is read on
kh '                    self.ended = true;' '                    self.ended = self.blocks.is_empty();' \
   uname_is_the_one_asked_for
# KC4 a name not told apart is taken for another system
kh '            "Darwin" => Some(self == Os::Macos),' \
   '            "Darwin" | "MINGW" => Some(self == Os::Macos),' \
   what_asks_uname_another_way_is_not_guessed
# KC5 a second arm is passed over
kh '                    if !closes && matches!(self.blocks.last(), Some(Block::Asked { .. })) {' \
   '                    if !closes && self.blocks.is_empty() {' \
   what_asks_uname_another_way_is_not_guessed
# KC6 a file that ends inside a block is read
kh '    if !r.ended && !r.blocks.is_empty() {' '    if r.ended && !r.blocks.is_empty() {' \
   what_asks_uname_another_way_is_not_guessed
# KC7 a knife in a loop counts as one
kh '        Ok(before.1 && !on_uname && !opened && (!chained || starts))' \
   '        Ok(before.1 && !on_uname && (!opened || n > 0) && (!chained || starts))' \
   a_knife_in_a_block_nobody_can_read_is_said
# KC8 a knife behind a test counts as run
kh '        let starts = KNIFE_PROGRAMS.contains(&first.as_str()) || self.funcs.contains(&first);' \
   '        let starts = KNIFE_PROGRAMS.contains(&first.as_str()) || !self.funcs.is_empty();' \
   a_knife_in_a_block_nobody_can_read_is_said
# KC9 a line that may end the file is passed over
kh '                self.may_end.get_or_insert(n);' '                self.may_end.get_or_insert(usize::MAX);' \
   a_knife_in_a_block_nobody_can_read_is_said
# KC10 the knives at a page file's end that are none make it unread
kh '        let starts = KNIFE_PROGRAMS.contains(&first.as_str()) || self.funcs.contains(&first);' \
   '        let starts = KNIFE_PROGRAMS.contains(&first.as_str()) && self.funcs.contains(&first);' \
   a_block_with_no_knife_in_it_is_passed_over
# KC11 an exit inside a function ends the file
kh '            } else if w == "exit" && !is_def && self.now().0 {' \
   '            } else if w == "exit" && (!is_def || n > 0) && self.now().0 {' \
   a_block_with_no_knife_in_it_is_passed_over
# KC12 a control is not counted
kh '    out.controls = controls_in(&run);' '    out.controls = controls_in(&run) / 2;' \
   a_block_with_no_knife_in_it_is_passed_over
# KC13 an exit 0 is taken for a red end; KC14 a red end makes the knives after it unread
kh '    let red = |n: &str| n.parse::<u8>().is_ok_and(|n| n > 0);' \
   '    let red = |n: &str| n.parse::<u8>().is_ok_and(|n| n > 0 || n == 0);' \
   a_knife_in_a_block_nobody_can_read_is_said
kh '                if !ends_red(t) {' '                if !ends_red(t) || n > 0 {' \
   a_file_that_ends_red_loses_nothing_quietly
# KC15 a call that the other scan reads as no knife is passed over
kh '        } else if before.0 && calls > 0 {' '        } else if before.0 && calls > 99 {' \
   a_knife_in_a_block_nobody_can_read_is_said
# KC16 a knife called through two functions is passed over; KC17 two of them in one are read as one
ka() { python3 -I scripts/knife.py xtask/src/knife_anchors.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aib-xtask --locked "$3"; }
ka '                None => match through(&ws[body..], &funcs) {' \
   '                None => match through(&ws[body..], &funcs).map(|t| t.filter(|t| t.rest.is_empty())) {' \
   a_function_that_calls_a_knife_function_is_read
ka '        if found.is_some() {' '        if found.is_some() && funcs.is_empty() {' \
   a_function_that_calls_a_knife_function_is_read
# KC18 the lines of a quoted word are read as commands; KC19 what stands after the word is not read;
# KC20 a quote nobody closes is not said
kh '        quote = left_open(rest);' '        quote = left_open(rest).filter(|_| n > 99);' \
   the_lines_of_a_quoted_word_are_no_commands
kh '                quote = None;' '                quote = None; if n > 0 { continue; }' \
   the_lines_of_a_quoted_word_are_no_commands
kh '    if !r.ended && quote.is_some() {' '    if !r.ended && quote.is_some() && name.is_empty() {' \
   the_lines_of_a_quoted_word_are_no_commands
