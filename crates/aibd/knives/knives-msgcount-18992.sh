#!/usr/bin/env bash
# aib-knives: os=unix
# MC1–MC7 (18992; 5b560 FINDING-aibd-cpu-message-counts 12-08): the seat list and the contacts
# count every row in one pass and read the message library again only when it changed. Each,
# broken, turns its own test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per test target
mc() { python3 -I scripts/knife.py crates/aibd/src/contacts.rs "$1" "$2" --expect-fail "contacts::tests::$3" \
  -- cargo test -p aibd --locked --lib "contacts::tests::$3"; }
mk() { python3 -I scripts/knife.py crates/aibd/src/contacts.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test contacts_counts_kept "$3"; }
ms() { python3 -I scripts/knife.py crates/aib-store/src/messages.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aib-store --locked --test messages "$3"; }
# MC1 kept facts are used after the library changed
mk '            if *m == mark && at.elapsed() < KEEP_FACTS {' '            if (*m == mark || !mark.path.as_os_str().is_empty()) && at.elapsed() < KEEP_FACTS {' the_lists_read_the_library_again_only_when_it_changed
# MC2 the library is read again on every answer (what made one core busy)
mk '            if *m == mark && at.elapsed() < KEEP_FACTS {' '            if *m == mark && at.elapsed() < KEEP_FACTS && m.writes == u64::MAX {' the_lists_read_the_library_again_only_when_it_changed
# MC3 a write is not counted
ms '            WRITES.fetch_add(1, Ordering::SeqCst);' '            WRITES.fetch_add(0, Ordering::SeqCst);' every_write_of_any_library_in_the_process_is_counted
# MC4 a message to oneself counts twice on the page's own row
mc '                if f.to_key == m && f.from_key != m {' '                if f.to_key == m {' one_pass_counts_every_key_as_key_by_key_did
# MC5 for the start-up token the receiver's row is not dated by the message
mc '                (f.to_key != f.from_key).then_some(f.to_key.as_str()),' '                (f.to_key != f.from_key && f.to_key.is_empty()).then_some(f.to_key.as_str()),' one_pass_counts_every_key_as_key_by_key_did
# MC6 an open decide is counted for messages not to the page
mc '            if to_me && f.decide_open {' '            if f.decide_open {' one_pass_counts_every_key_as_key_by_key_did
# MC7 another program's write is missed: only this process's write count is compared (aeb5c REVIEW-pr968 L1)
mk '            if *m == mark && at.elapsed() < KEEP_FACTS {' '            if m.writes == mark.writes && m.path == mark.path && at.elapsed() < KEEP_FACTS {' the_lists_read_the_library_again_only_when_it_changed
