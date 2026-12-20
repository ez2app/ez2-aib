#!/usr/bin/env bash
# aib-knives: os=any
# IX1–IX7 (18992 12-15; 9ad07 / Andy: the seat window's 訊息 said 0 with 27 open,
# DESIGN-seat-inbox-open-18992-1215 甲): a seat's inbox_open is what its seat_inbox lists (read
# included, closed and failed not), a host / 管理網站 seat's the owner's alone; on the page's
# seat list and contacts row.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
M=crates/aibd/src/messages.rs
C=crates/aibd/src/contacts.rs
S=crates/aibd/src/seats.rs
# the test names written out: the knife contract reads only $1..$9
count_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail contacts::tests::a_seats_open_mail_counts_what_its_inbox_lists \
  -- cargo test -p aibd --locked --lib contacts::tests::a_seats_open_mail_counts_what_its_inbox_lists; }
list_() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail seats::tests::the_seat_list_shows_what_each_seat_left_unread_for_the_person \
  -- cargo test -p aibd --locked --lib seats::tests::the_seat_list_shows_what_each_seat_left_unread_for_the_person; }
# IX1 a read letter not counted open (reason: not_what_inbox_lists)
count_ crates/aibd/src/messages.rs '        Some(Status::Queued | Status::Delivered | Status::Read)' '        Some(Status::Queued | Status::Delivered)'
# IX2 a closed letter counted (reason: not_what_inbox_lists)
count_ crates/aibd/src/messages.rs '        Some(Status::Queued | Status::Delivered | Status::Read)' '        Some(Status::Queued | Status::Delivered | Status::Read | Status::Done)'
# IX3 a failed letter counted (reason: not_what_inbox_lists)
count_ crates/aibd/src/messages.rs '    listed && item.get("failed").and_then(Value::as_bool) != Some(true)' '    listed && (item.get("failed").and_then(Value::as_bool) != Some(true) || listed)'
# IX4 a host seat's count takes another seat's letter (reason: host_counts_other_mail)
count_ crates/aibd/src/contacts.rs '            c.inbox_open_host += u64::from(f.open_host);' '            c.inbox_open_host += u64::from(f.open_host || f.open);'
# IX5 a host seat given every open letter's count (reason: host_counts_other_mail)
count_ crates/aibd/src/contacts.rs '    if crate::seat_send::person_only(mode) {' '    if crate::seat_send::person_only(mode) && false {'
# IX6 the seat list not given the count (reason: open_letters_not_counted)
list_ '            o.insert("inbox_open".into(), serde_json::json!(open));' '            o.insert("inbox_open".into(), serde_json::json!(open * 0));'
# IX7 the seat list's count not by the seat's mode (reason: host_counts_other_mail)
list_ '        let open = crate::contacts::open_for(&m, v["mode"].as_str());' '        let open = crate::contacts::open_for(&m, v["mode"].as_str().filter(|_| false));'
