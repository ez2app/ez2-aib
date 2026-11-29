#!/usr/bin/env bash
# aib-knives: os=unix
# Host seat swap r1 (DESIGN-host-seat-swap-handoff-c2f0b-1129, ebab8 11:55, 3e53b PRE-READ): a seat with no tool to
# write a handoff is not asked, is closed for the swap and waited for only in a turn; the words name web tools; a run
# an earlier aibd left says so. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
ps() { python3 -I scripts/knife.py crates/aibd/src/preview_swap.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "preview_swap::tests::$3"; }
st() { python3 -I scripts/knife.py crates/aib-store/src/managed_test.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-store --locked --lib "managed_test::tests::$3"; }
# PS1 every seat typed the words, host / safe too (they cannot write one: the 300 s wait)
ps '        m if crate::seat_pending::mode_may_read(m) => None,' '        m if crate::seat_pending::mode_may_read(m) || m.is_some() || m.is_none() => None, // knife' \
   a_seat_with_no_handoff_tool_is_not_asked_and_waited_for_only_in_a_turn
# PS2 a host seat in its turn not waited for (the swap cuts a host_exec)
ps '                waiting.push(seat.clone());' '                let _ = &waiting; // knife' \
   a_seat_with_no_handoff_tool_is_not_asked_and_waited_for_only_in_a_turn
# PS3 not closed for the swap (a seat judged between turns starts again just before the stop, L1)
ps '                set.insert(seat.clone());' '                let _ = &set; // knife' \
   a_seat_with_no_handoff_tool_is_not_asked_and_waited_for_only_in_a_turn
# PS4 a mode not read said as host / safe (3e53b N)
ps '        None => Some("mode_unread"),' '        None => Some("no_handoff_tool"), // knife' \
   a_seat_with_no_handoff_tool_is_not_asked_and_waited_for_only_in_a_turn
# PS5 the words tell a web seat a terminal command again
ps '    "預覽要換版了:請現在用 pending_write 寫交接,寫好用 seat_handoff 回報那份的路徑;約 5 分鐘後這一席會停下、換版後再接著做。";' \
   '    "預覽要換版了:請現在寫交接(aib handoff),寫好用 pending_write / seat_handoff 回報;約 5 分鐘後這一席會停下。"; // knife' \
   the_handoff_words_name_web_tools_and_no_terminal_command
# ST1 the start sweep changes every unfinished row, a timed-out one too (L2)
st '                "UPDATE host_exec_log SET stopped = ?2 WHERE stopped = ?1 AND rc IS NULL",' \
   '                "UPDATE host_exec_log SET stopped = ?2 WHERE rc IS NULL AND ?1 = ?1", // knife' \
   a_run_an_earlier_aibd_left_running_is_marked_at_start
# SW1 / SW2 a door unwired (3e53b REVIEW-swaphandoff L: only a preview runs them, the source pins them)
sw() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "preview_swap::tests::$4"; }
sw crates/aibd/src/sessions.rs '        if crate::preview_swap::closed(seat_id) {' '        if false && crate::preview_swap::closed(seat_id) { // knife' \
   the_swap_doors_are_wired_where_a_text_is_written_and_a_host_run_starts
sw crates/aibd/src/host_exec.rs '    if crate::preview_swap::swapping() {' '    if false && crate::preview_swap::swapping() { // knife' \
   the_swap_doors_are_wired_where_a_text_is_written_and_a_host_run_starts
