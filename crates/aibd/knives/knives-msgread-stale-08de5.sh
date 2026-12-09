#!/usr/bin/env bash
# aib-knives: os=unix
# a message_read / message_done that meets a newer revision from the deliverer / mail_nudge writes again, not drops (#913 Pro 13, ebab8 12-03 pv15 #1)
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# MR1 (one write only: the read lost to the deliverer's revision is dropped, 200 and still queued)
python3 -I scripts/knife.py crates/aibd/src/messages.rs \
  'const MOVE_TRIES: usize = 3;' \
  'const MOVE_TRIES: usize = 1;' \
  --expect-fail 'messages::tests::a_read_that_meets_a_newer_revision_reads_again' \
  -- cargo test -p aibd --locked --lib 'messages::tests::a_read_that_meets_a_newer_revision_reads_again'
# MR2 (the Stale branch gone: a row moved on is never written again)
python3 -I scripts/knife.py crates/aibd/src/messages.rs \
  '            Updated::Stale(cur) if again(&cur) => match make(&cur) {' \
  '            Updated::Stale(cur) if false && again(&cur) => match make(&cur) {' \
  --expect-fail 'messages::tests::a_read_that_meets_a_newer_revision_reads_again' \
  -- cargo test -p aibd --locked --lib 'messages::tests::a_read_that_meets_a_newer_revision_reads_again'
# MD1 (one write on message_done: a nudge between the closer's check and the write is a 409)
python3 -I scripts/knife.py crates/aibd/src/messages.rs \
  'const MOVE_TRIES: usize = 3;' \
  'const MOVE_TRIES: usize = 1;' \
  --expect-fail 'messages::tests::a_close_that_meets_a_nudge_closes_again' \
  -- cargo test -p aibd --locked --lib 'messages::tests::a_close_that_meets_a_nudge_closes_again'
# MD2 (done_again is the old wide rule, status kept and not failed: a write that keeps the status, a priority, a draft edit, is closed over; 3e53b L1)
python3 -I scripts/knife.py crates/aibd/src/messages.rs \
  '    rest(&seen.item) == rest(&r.item)' \
  '    (false && rest(&seen.item) == rest(&r.item)) || (status_of(seen) == status_of(r) && r.item.get("failed").and_then(Value::as_bool) != Some(true))' \
  --expect-fail 'messages::tests::a_close_that_meets_a_nudge_closes_again' \
  -- cargo test -p aibd --locked --lib 'messages::tests::a_close_that_meets_a_nudge_closes_again'
# MD3 (mail_nudge's two fields not set aside: a nudge between the check and the write is a 409 again)
python3 -I scripts/knife.py crates/aibd/src/messages.rs \
  'const NUDGE_FIELDS: [&str; 2] = ["nudged", "nudged_at"];' \
  'const NUDGE_FIELDS: [&str; 2] = ["-", "-"];' \
  --expect-fail 'messages::tests::a_close_that_meets_a_nudge_closes_again' \
  -- cargo test -p aibd --locked --lib 'messages::tests::a_close_that_meets_a_nudge_closes_again'
# MR4 (a host seat reads again a row refused meanwhile: 3e53b / f163c N1)
python3 -I scripts/knife.py crates/aibd/src/messages.rs \
  '    open_to_read(r) && (!host || host_reads_row(r))' \
  '    open_to_read(r) || host' \
  --expect-fail 'messages::tests::a_read_that_meets_a_newer_revision_reads_again' \
  -- cargo test -p aibd --locked --lib 'messages::tests::a_read_that_meets_a_newer_revision_reads_again'
# MR3 (message_read answers with the row read before the writes)
python3 -I scripts/knife.py crates/aibd/src/messages.rs \
  '    let last = now_row.unwrap_or(last);' \
  '    let last = last; let _ = now_row;' \
  --expect-fail 'messages::tests::a_read_that_meets_a_newer_revision_reads_again' \
  -- cargo test -p aibd --locked --lib 'messages::tests::a_read_that_meets_a_newer_revision_reads_again'
