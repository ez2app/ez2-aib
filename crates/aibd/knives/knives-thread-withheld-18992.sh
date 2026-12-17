#!/usr/bin/env bash
# aib-knives: os=any
# TW1–TW9 (18992 12-18; 9ad07 12-17, afb95 ruling L): a dgrs seat's thread_view gives a post it
# may not read as one line saying why (`withheld`), with len and body_sha256, and never any
# part of its text; a safe seat still reads the whole text and gets no such line. Each, broken,
# turns its own test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
tv() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test threads_dgrs_view "$3"; }
tc() { python3 -I scripts/knife.py crates/aibd/src/ctl.rs "$1" "$2" --expect-fail "ctl::tests::$3" \
        -- cargo test -p aibd --locked --bin aibd "ctl::tests::$3"; }
tu() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" --expect-fail "threads::tests::$3" \
        -- cargo test -p aibd --locked --lib "threads::tests::$3"; }
# TW1 a held post says nothing (reason: held_without_why)
tv '                    let held_from_dgrs = s.with_body && !body;' \
   '                    let held_from_dgrs = s.with_body && !body && false;' \
   a_dgrs_seat_reads_no_safe_seats_text_in_a_thread
# TW2 the line carries the text (reason: safe_text_to_dgrs)
tv '                            m.insert(WITHHELD.into(), json!(withheld_why(p)));' \
   '                            m.insert(WITHHELD.into(), json!(format!("{} {}", withheld_why(p), p.body.as_deref().unwrap_or_default())));' \
   a_dgrs_seat_reads_no_safe_seats_text_in_a_thread
# TW3 every post gets the line, a read one and a safe seat's own view too (reason: withheld_on_a_read_post)
tv '                    let held_from_dgrs = s.with_body && !body;' \
   '                    let held_from_dgrs = s.with_body || !body;' \
   a_dgrs_seat_reads_no_safe_seats_text_in_a_thread
# TW4 a safe seat loses the text (reason: safe_seat_lost_text)
tv '                    let mut o = post_object(p, *at, &deliveries, &marks, &s.key, body);' \
   '                    let mut o = post_object(p, *at, &deliveries, &marks, &s.key, body && !s.safe);' \
   a_dgrs_seat_reads_no_safe_seats_text_in_a_thread
# TW5 a safe sender is said as unsaid (reason: safe_not_said)
tu '        Some(true) => WITHHELD_SAFE,' '        Some(true) => WITHHELD_UNSAID,' \
   a_post_held_from_a_dgrs_seat_says_why_in_one_line
# TW6 a post that does not say is said as a safe seat's (reason: unsaid_not_said)
tu '        None => WITHHELD_UNSAID,' '        None => WITHHELD_SAFE,' \
   a_post_held_from_a_dgrs_seat_says_why_in_one_line
# TW7 the switch being off is said as a safe sender (reason: switch_off_not_said)
tu '        Some(false) => WITHHELD_SWITCH_OFF,' '        Some(false) => WITHHELD_SAFE,' \
   a_post_held_from_a_dgrs_seat_says_why_in_one_line
# TW8 (afb95 REVIEW 408d48392e M1) the seat's thread_view prints a held post blank (reason: withheld_printed_blank)
tc '        (None, Some(why)) => format!(' '        (None, Some(why)) if why.is_empty() => format!(' \
   a_withheld_post_prints_its_line_not_a_blank
# TW9 the whole sha is printed, not its first 16 (reason: whole_sha_printed)
tc '                .take(16)' '                .take(64)' \
   a_withheld_post_prints_its_line_not_a_blank
echo "knives-thread-withheld: 全咬"
