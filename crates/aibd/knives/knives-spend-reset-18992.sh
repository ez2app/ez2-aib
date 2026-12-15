#!/usr/bin/env bash
# aib-knives: os=any
# SR1–SR6 (18992 12-15; Andy 18:2x 「可歸零」 via 9ad07): the key spend the old way counted is
# cleared once, the book copied first; only key_spent_usd / key_spent_month change; a book with
# the mark, one that does not read, or none, is left as it is; the list says since when.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
# the test name written out: the knife contract reads only $1..$9
sr() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::the_key_spend_is_cleared_once_and_nothing_else_changes \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_key_spend_is_cleared_once_and_nothing_else_changes; }
# SR1 cleared again with the mark there (reason: cleared_twice)
sr $'    if b.spend_reset_v2.is_some() {\n        return SpendResetDone::Already;' $'    if b.spend_reset_v2.is_some() && false {\n        return SpendResetDone::Already;'
# SR2 another field cleared too (reason: other_fields_changed)
sr $'    b.key_spent_month.clear();\n    b.spend_reset_v2 = Some(SpendReset {' $'    b.key_spent_month.clear();\n    b.key_caps_usd.clear();\n    b.spend_reset_v2 = Some(SpendReset {'
# SR3 no copy kept (reason: no_copy)
sr '        .and_then(|mut f| std::io::Write::write_all(&mut f, &bytes));' '        .and_then(|mut f| std::io::Write::write_all(&mut f, &bytes[..0]));'
# SR4 the mark not written (reason: mark_not_written)
sr $'    match write_book(home, &b) {\n        Ok(()) => SpendResetDone::Cleared,' $'    b.spend_reset_v2 = None;\n    match write_book(home, &b) {\n        Ok(()) => SpendResetDone::Cleared,'
# SR5 a book that does not read written over (reason: unread_book_written)
sr $'    let Ok(mut b) = serde_json::from_slice::<Book>(&bytes) else {\n        return SpendResetDone::Unread;' $'    let Ok(mut b) = serde_json::from_slice::<Book>(&bytes).or_else(|_| Ok::<Book, serde_json::Error>(Book::default())) else {\n        return SpendResetDone::Unread;'
# SR6 the list does not say since when (reason: since_not_said)
sr '.and(book.spend_reset_v2.as_ref()).map(|r| r.at),' '.and(book.spend_reset_v2.as_ref()).map(|r| r.at).filter(|_| false),'
