#!/usr/bin/env bash
# aib-knives: os=any
# aib-knives: job=rust
# RB1-RB25 (18992 12-11, DESIGN-site-seat-read-by-card r4 §11.5, r5 §12.8): a 管理網站 seat's status, logs
# and cache flush go on its customer's card; the entry's answer is read from its raw bytes, its size
# first, each answer with its own exit code, a log's lines whole and nothing in them that steers;
# what the card's entry offers is asked and asked again; a seat keeps its pace and waits for the
# card's turn. Each, put in, must turn its test red. Run from the repo root.
# RBC1 is not in this file: a new kind of entry ask is refused by the compiler (every match on EntryAsk
# lists each kind), which knife.py cannot count; its receipt is apart (README of the review packet).
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
cr() { python3 -I scripts/knife.py crates/aibd/src/site_card_read.rs "$1" "$2" --expect-fail "site_card_read::tests::$3" \
         -- cargo test -p aibd --locked --lib "site_card_read::tests::$3"; }
ss() { python3 -I scripts/knife.py crates/aibd/src/site_seat.rs "$1" "$2" --expect-fail "site_seat::tests::$3" \
         -- cargo test -p aibd --locked --lib "site_seat::tests::$3"; }
eh() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail "site_card_read::tests::$3" \
         -- cargo test -p aibd --locked --lib "site_card_read::tests::$3"; }
# RB1 a log read as gate_read reads (clean): its capitals, `/`, `()` and `=` are gone (red on log_ok_whole)
cr '    String::from_utf8_lossy(raw)' \
   '    std::borrow::Cow::<str>::Owned(crate::ez2_host::clean(raw).join(" ")) // knife' \
   a_log_is_read_as_the_host_wrote_it_and_only_so
# RB2 the size not looked at: an answer past its cap is read (red on cap_plus_one)
cr '    if out.len() as u64 > crate::ez2_host::entry_cap(ask) {' \
   '    if false && out.len() as u64 > crate::ez2_host::entry_cap(ask) { // knife' \
   an_answer_past_its_cap_is_too_long_and_one_at_it_is_read
# RB3 a log's cap is the gate's own 160 KiB (r5 §12.8): 2000 lines do not fit (red on cap_2000)
eh '            u64::from(*lines) * (aib_cloud::svc::LOG_LINE_MAX as u64 + 1) + ENTRY_HEAD_MAX' \
   '            MAX_ANSWER + u64::from(*lines) * 0 * ENTRY_HEAD_MAX // knife' \
   an_answer_past_its_cap_is_too_long_and_one_at_it_is_read
# RB4 the number of lines not held to the head's N (red on fewer)
cr '    (lines.len() == n as usize).then(|| lines.into_iter().map(steady).collect())' \
   '    (!lines.is_empty() && n > 0).then(|| lines.into_iter().map(steady).collect()) // knife' \
   a_log_is_read_as_the_host_wrote_it_and_only_so
# RB5 an empty line dropped (red on empty_line_is_a_line)
cr "    let lines: Vec<&[u8]> = body.split(|b| *b == b'\\n').collect();" \
   "    let lines: Vec<&[u8]> = body.split(|b| *b == b'\\n').filter(|l| !l.is_empty()).collect(); // knife" \
   a_log_is_read_as_the_host_wrote_it_and_only_so
# RB6 a status's exit not held to the exit code (aeb5c r3 L5) (red on exit_not_rc)
cr '    if rc != i32::from(exit) {' \
   '    if rc != i32::from(exit) && false { // knife' \
   a_status_is_one_line_of_its_three_keys_with_its_exit
# RB7 a JSON over more than one line taken (afb95 r1 N3) (red on json_over_two_lines)
cr "    if body.iter().any(|b| *b == b'\\n' || *b == b'\\r') {" \
   "    if body.iter().any(|b| *b == b'\\r') { // knife" \
   a_status_is_one_line_of_its_three_keys_with_its_exit
# RB8 a log line's control characters passed on (ESC, NUL) (red on esc)
cr "        .map(|c| if steers(c) { '\\u{FFFD}' } else { c })" \
   "        .map(|c| if steers(c) && c > '\\u{7f}' { '\\u{FFFD}' } else { c }) // knife" \
   a_log_line_is_lossy_and_nothing_in_it_steers
# RB9 a right-to-left override passed on (afb95 r4 N1) (red on rlo_zero_width)
cr "            | '\\u{202a}'..='\\u{202e}'" \
   "            | '\\u{202a}'..='\\u{202d}' // knife" \
   a_log_line_is_lossy_and_nothing_in_it_steers
# RB10 nothing said with exit 2 read as the host's no-answer (it is the entry's refusal, aeb5c L9) (red on rc2_empty)
cr '            2 => Err(ENTRY_REFUSED),' \
   '            2 => Ok(no(UNAVAILABLE)), // knife' \
   nothing_said_a_stop_and_a_refusal_are_told_apart
# RB11 a log answer taken with another exit code (red on log_answer_rc)
cr '        (el::LOG_UNREAD, 3) if alone => Ok(no(LOG_UNREAD)),' \
   '        (el::LOG_UNREAD, _) if alone => Ok(no(LOG_UNREAD)), // knife' \
   each_log_answer_comes_with_its_own_exit_code
# RB12 a cache flush's exit not held to its failed parts (red on rc3_without_failed)
cr '    if rc != if failed { 3 } else { 0 } {' \
   '    if rc != if failed { 3 } else { rc } { // knife' \
   a_cache_flush_is_its_three_parts_or_its_words
# RB13 a log from a push on sent to an entry that offers no since-push (afb95 r3 N1) (red on entry_asked_past_the_answers)
ss '        } => &["logs", "since-push"],' \
   '        } => &["logs"], // knife' \
   a_seat_asks_only_what_the_cards_entry_offers
# RB14 what the entry offers is not looked at (red on entry_asked_past_the_answers)
ss '    if !offer_words(entry)' \
   '    if false && !offer_words(entry) // knife' \
   a_seat_asks_only_what_the_cards_entry_offers
# RB15 what the entry offers kept for ever (aeb5c r3: an updated host is never seen) (red on too_old_kept)
ss '            .find(|(c, t, _)| c == card && at.saturating_duration_since(*t) < OFFERS_FOR)' \
   '            .find(|(c, t, _)| c == card && at.saturating_duration_since(*t) < OFFERS_FOR * 1000) // knife' \
   a_seat_asks_only_what_the_cards_entry_offers
# RB16 the AI shown another name of the site than its seat's code (red on seats_code)
ss '    v["site"] = json!(held.site);' \
   '    v["site"] = json!(held.domain); // knife' \
   a_seats_read_goes_on_its_card_and_shows_its_own_code
# RB17 the status's own name of the site (s-…) reaches the AI (r3 §10.1) (red on status_narrowed)
ss '                hide.push(n.as_str());' \
   '                hide.push(n.as_str().get(..0).unwrap_or_default()); // knife' \
   a_seats_status_and_flush_are_read_and_narrowed
# RB18 a seat reads as fast as it asks (red on entry_asked_past_the_answers)
ss '        if let Some((_, _, t)) = last.iter().find(|(s, k, _)| s == seat && *k == kind) {' \
   '        if let Some((_, _, t)) = last.iter().find(|(s, k, _)| s == seat && *k == kind && false) { // knife' \
   a_seat_reads_at_its_pace_and_waits_for_the_cards_turn
# RB19 the card's turn not waited for (red on turn_not_waited)
ss '        if !matches!(got, Err("ez2_too_fast")) || waited >= READ_TURNS || !wait() {' \
   '        if !matches!(got, Err("ez2_too_fast")) || waited >= READ_TURNS || !wait() || true { // knife' \
   a_seat_reads_at_its_pace_and_waits_for_the_cards_turn
# RB20 an empty log says nothing about itself (red on empty_note)
ss '            if text.is_empty() {' \
   '            if text.is_empty() && false { // knife' \
   a_seats_read_goes_on_its_card_and_shows_its_own_code
# RB21 the tool takes the host's four sources only (aeb5c r5 L11: web refused) (red on web_refused)
ss '            if aib_cloud::entryline::Source::parse(source).is_none() {' \
   '            if aib_cloud::svc::LogSource::parse(source).is_none() { // knife' \
   the_log_tool_takes_web_and_since_push_never_with_minutes
# RB22 minutes and since_push both taken (red on both)
ss '            if minutes.is_some() && since_push.is_some() {' \
   '            if minutes.is_some() && since_push.is_some() && false { // knife' \
   the_log_tool_takes_web_and_since_push_never_with_minutes
# RB23 a log line saying the gate's words is read as the gate's refusal (afb95 L1 on c9b1ea3992) (red on refusal_in_a_log_is_text)
cr '    if out.starts_with(b"gate_refused\n") {' \
   '    if out.windows(13).any(|w| w == b"gate_refused\n") { // knife' \
   nothing_said_a_stop_and_a_refusal_are_told_apart
# RB24 a line or paragraph separator reaches whoever reads the log (afb95 N1 on c9b1ea3992) (red on \u{2028})
cr "            | '\\u{2028}'..='\\u{2029}'" \
   "            | '\\u{2029}'..='\\u{2029}' // knife" \
   a_log_line_is_lossy_and_nothing_in_it_steers
# RB25 a tag character (invisible orders) reaches whoever reads the log (aeb5c L1 on c9b1ea3992) (red on \u{e0041})
cr "            | '\\u{e0000}'..='\\u{e007f}'" \
   "            | '\\u{e0000}'..='\\u{e0000}' // knife" \
   a_log_line_is_lossy_and_nothing_in_it_steers
echo "knives-site-read-by-card-18992: all bite"
