#!/usr/bin/env bash
# aib-knives: os=unix
# PR1-PR8, W1-W7, PW1-PW10 a web seat reads the pending folder read-only through aibd (PREREAD-seat-pending-read-a9136-1121; 519d0 11-21 11:21)
set -euo pipefail
pr() { python3 -I scripts/knife.py crates/aibd/src/seat_pending.rs "$1" "$2" --expect-fail "seat_pending::tests::$3" \
        -- cargo test -p aibd --locked --lib "seat_pending::tests::$3"; }
# PR1 any kind is read
pr '    if !seat_listed(file) {' '    if file.is_empty() { // knife' \
   a_seat_reads_a_listed_kind_only_with_mail_masked
# PR2 a link is read
pr '        Ok(m) if m.file_type().is_symlink() => return Err("pending_refused"),' '        Ok(m) if m.len() == u64::MAX => return Err("pending_refused"), // knife' \
   a_link_in_the_pending_folder_is_not_read
# PR3 mail is not masked
pr '    let text = crate::docs::mask_mail(&String::from_utf8_lossy(&bytes));' '    let text = String::from_utf8_lossy(&bytes).into_owned(); // knife' \
   a_seat_reads_a_listed_kind_only_with_mail_masked
# PR4 the list names any kind
pr '|| !seat_listed(&name) ||' '|| name.is_empty() ||' \
   the_list_gives_listed_names_by_prefix_and_no_more_than_the_cap
# PR5 the list has no cap
pr '    rows.truncate(LIST_MAX);' '    let _ = LIST_MAX; // knife' \
   the_list_gives_listed_names_by_prefix_and_no_more_than_the_cap
# PR6 (5d33a 題 3) no reads-a-minute cap
pr '    if list.len() >= cap {' '    if list.len() >= cap.saturating_add(usize::MAX) { // knife' \
   a_safe_seat_never_reads_and_a_seat_reads_a_bounded_number_a_minute
# PR7 (5d33a L1) a safe seat reads the pending folder
pr '    matches!(mode, Some("work" | "dgrs"))' '    matches!(mode, Some("work" | "dgrs" | "safe")) // knife' \
   a_safe_seat_never_reads_and_a_seat_reads_a_bounded_number_a_minute
# PR8 (5d33a 題 1) a RELAY- text is not marked as data
pr '    let text = if file.starts_with("RELAY-") {' '    let text = if file.is_empty() { // knife' \
   a_seat_reads_a_listed_kind_only_with_mail_masked
# W1 another seat's code is written (`code` stays read: dropping its only use is an unused
# variable, a compile error under CI's -D warnings, and the knife missed with no test run)
pr '        Some(w) if w == code => None,' '        Some(w) if w == code || !code.is_empty() => None, // knife' \
   a_seat_writes_only_its_own_listed_names
# W2 any kind is written
pr '    "HANDOFF-",' '    "HANDOFF-", "RELAY-", "SUMMARY-", "DECISION-", "SIGN-", // knife' \
   a_seat_writes_only_its_own_listed_names
# W3 a link is written over
pr '        Some(false) => return Err("pending_refused"),' '        Some(false) => None, // knife' \
   a_review_written_over_keeps_the_earlier_one
# W5 no size cap on a write
pr '    if text.len() > WRITE_MAX {' '    if text.len() > usize::MAX - 1 { // knife' \
   a_review_written_over_keeps_the_earlier_one
# W6 (5d33a L1) a REVIEW- written over loses its earlier text
pr '            at::link(&dir, file, to)' '            if to.is_empty() { at::link(&dir, file, to) } else { Ok(()) } // knife' \
   a_review_written_over_keeps_the_earlier_one
# W7 (5d33a L2) any character in a written name
pr "            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));" "            .all(|b| b != b'/'); // knife" \
   a_seat_writes_only_its_own_listed_names
# PW1 (DESIGN-aib-board-api r1 §11 1) a kind off the list is answered as bad characters
pr '        return Some("pending_kind_unlisted");' '        return Some("pending_name_chars"); // knife' \
   each_refused_name_says_which_rule_it_broke
# PW2 a HANDOFF- with its code not first is answered as another seat's
pr '        None if OWNER_FIRST.contains(kind) => Some("pending_owner_first"),' '        None if OWNER_FIRST.contains(kind) && kind.is_empty() => Some("pending_owner_first"), // knife' \
   each_refused_name_says_which_rule_it_broke
# PW3 a secret-looking name is written
pr '    if crate::docs::secret_name(file) {' '    if crate::docs::secret_name(file) && file.is_empty() { // knife' \
   each_refused_name_says_which_rule_it_broke
# PW4 the secret hint does not name the mark it found
pr '                .find(|m| low.contains(*m))' '                .find(|m| low.contains(*m) && m.is_empty()) // knife' \
   each_refused_name_says_which_rule_it_broke
# PW5 (§11 2) evidence is written writable
pr '        at::read_only_mode()' '        at::read_only_mode() | at::file_mode() // knife' \
   evidence_is_written_read_only_and_can_be_written_again
# PW6 (§11 3) a write the journal refused is answered as on record
pr '    matches!(put, Ok(Some(Ok(_))))' '    matches!(put, Ok(Some(Ok(_)))) || put.is_ok() // knife' \
   the_answer_says_whether_the_journal_took_the_write
# PW7 (#1019 L1) the answer says on record whatever the store did
pr '    let on_record = journaled(&put);' '    let on_record = journaled(&put) || !sha.is_empty(); // knife' \
   a_write_the_store_refuses_is_answered_as_not_on_record
# PW8 (#1019 M1) the seat is not told its write is not on record
python3 -I scripts/knife.py crates/aibd/src/ctl.rs '    if r["journal"] == false {' '    if r["journal"] == false && file.is_empty() { // knife' --expect-fail ctl::tests::a_pending_write_not_on_record_tells_the_seat \
  -- cargo test -p aibd --locked --bin aibd ctl::tests::a_pending_write_not_on_record_tells_the_seat
# PW9 (afb95 #1019 L1) a kept text is replaced by the next one of the same second (red on same_second_lost)
python3 -I scripts/knife.py crates/aibd/src/seat_carry.rs '        Ok(linkat(dir, name, dir, to, nix::fcntl::AtFlags::empty())?)' '        let _ = unlinkat(dir, to, UnlinkatFlags::NoRemoveDir); Ok(linkat(dir, name, dir, to, nix::fcntl::AtFlags::empty())?) // knife' --expect-fail seat_pending::tests::writes_in_the_same_second_keep_every_earlier_text \
  -- cargo test -p aibd --locked --lib seat_pending::tests::writes_in_the_same_second_keep_every_earlier_text
# PW10 (afb95 #1019 N1) a write that failed leaves a copy (red on copy_left)
pr '            let _ = at::unlink(&dir, &k);' '            let _ = (&k, at::unlink); // knife' \
   a_write_that_fails_leaves_the_earlier_text_in_place
