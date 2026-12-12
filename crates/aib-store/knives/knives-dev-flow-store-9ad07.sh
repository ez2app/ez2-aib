#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 1.1a (FLOW 1.1 做法 r2; 18992 r1/r2, aeb5c r1): dev-flow.sqlite in
# crates/aib-store/src/flow.rs; FS13-FS19 its span API (1.1b part 2a). Each knife breaks one
# rule and must turn its own test red (scripts/knife.py: BITES only when the named test is among
# the failed). Run from the repo root.
# Picked up by the crate-knives job (job rust, the default); no aibd.yml step of its own (aeb5c N1).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# the file is written in each call: knife-anchors reads $1..$9 only (001c4 12-11)
ck() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }

# ---- 3.3.7 a read connection is kept and lent again (flow/reader.rs) ----
cr() { python3 -I scripts/knife.py crates/aib-store/src/flow/reader.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::reader::tests::; }
# FRK1 every read opens its own
cr '        let kept = self.conns().pop();' \
   '        let kept = self.conns().pop().filter(|_| false);' \
   reads_one_after_another_open_one_connection
# FRK2 one left in a transaction is lent again
cr '        if !c.is_autocommit() {' \
   '        if false && !c.is_autocommit() {' \
   one_left_in_a_transaction_is_not_lent_again
# FRK3 as many are kept as were ever used at once
cr '            if idle.len() < IDLE_MAX {' \
   '            if idle.len() < IDLE_MAX * 9 {' \
   no_more_than_eight_are_kept
# FRK4 the idle ones are closed after the writer's: -wal is left
python3 -I scripts/knife.py crates/aib-store/src/flow.rs '        self.idle.close();' \
   '        let _ = (&self.idle, reader::Idle::close);' --expect-fail a_file_closed_after_reads_leaves_no_wal \
   -- cargo test -p aib-store --locked --lib flow::reader::tests::

# ---- 3.3.10 an item's steps and tickets are found by the item ----
# IXK1 no index of the steps: an item with no step is looked for through them all
ck 'CREATE INDEX steps_of ON steps (item);' '' \
   an_items_steps_and_tickets_are_found_by_the_indexes
# IXK2 nor of the tickets
ck 'CREATE INDEX tickets_of ON tickets (item, kind);' '' \
   an_items_steps_and_tickets_are_found_by_the_indexes
# IXK3 a file from before gets none
ck '    if from < V_ITEM_INDEXES {' '    if from < V_ITEM_INDEXES && from == 0 {' \
   a_version_25_file_gets_the_indexes_and_keeps_its_rows
# IXK4 the first index is kept when the second cannot be made (afb95 r2 L1)
ck '        tx.execute_batch(ITEM_INDEXES)?;' \
   '        tx.execute_batch(&ITEM_INDEXES.replace("(item);", "(item); COMMIT; BEGIN IMMEDIATE;"))?;' \
   an_index_that_fails_leaves_the_file_as_it_was
# FS1 no INSERT trigger: INSERT OR REPLACE over a ticket goes through with recursive_triggers off
ck '    sql.push_str(&reuse_trigger(t.table, t.key));' \
   '    let _ = (reuse_trigger, t.key); // knife: no reuse trigger (both still used: -Dwarnings)' \
   a_replace_is_refused_with_recursive_triggers_off
# FS2 the column list no longer matches the table (a column added later and not to the trigger)
ck '    "body",' \
   '    // knife: body dropped from TICKET_COLS' \
   every_column_is_named_in_its_trigger
# FS3 the trigger skips a column: journaled 0 -> 1 with the body changed goes through
ck '        .filter(|c| **c != "journaled")' \
   '        .filter(|c| **c != "journaled" && **c != "body") // knife' \
   append_only_rows_refuse_update_delete_and_replace
# FS4 a 0-byte file is not called empty
ck '    if std::fs::metadata(path)?.len() == 0 {' \
   '    if std::fs::metadata(path)?.len() == u64::MAX { // knife' \
   an_empty_file_is_refused_and_left_as_it_is
# FS5 a file without a version is opened
ck '    if v == 0 {' \
   '    if v == -1 { // knife' \
   a_file_without_a_version_is_refused_and_left_as_it_is
# FS6 a file from a newer AIB is opened
ck '    if v > FLOW_SCHEMA {' \
   '    if v > FLOW_SCHEMA + 1 { // knife' \
   a_newer_file_is_refused
# FS7 rename instead of hard_link: a file already there is replaced
ck '    let made = match std::fs::hard_link(tmp, path) {' \
   '    let made = match std::fs::rename(tmp, path) { // knife' \
   publish_never_replaces_a_file_already_there
# FS8 a temporary file a stopped run left is not removed first
ck '    remove_tmp(&tmp)?; // a half-built file a stopped run left' \
   '    // knife: the half-built file is left' \
   a_left_temp_file_is_removed_and_nothing_else
# FS9 the same key with another body is answered as the same request
ck '                if sha == req.body_sha {' \
   '                if !sha.is_empty() { // knife' \
   the_same_key_answers_once_and_another_body_conflicts
# FS10 a stale rev is written over
ck '                Some(now) if now.rev != expected_rev => Ok(Renamed::Stale(Box::new(now))),' \
   '                Some(now) if now.rev == i64::MIN && expected_rev != 0 => Ok(Renamed::Stale(Box::new(now))), // knife' \
   a_stale_rev_is_refused_with_the_row_as_it_is
# FS11 rows without their event are not found
ck '                "SELECT id FROM {} WHERE journaled = 0 ORDER BY rowid",' \
   '                "SELECT id FROM {} WHERE journaled = 2 ORDER BY rowid", // knife' \
   unjournaled_rows_are_listed_until_marked
# FS12 an ended span can still change
ck '        &format!("WHEN NOT (OLD.end_at IS NULL AND {fixed})"),' \
   '        &format!("WHEN NOT ({fixed})"), // knife' \
   a_span_changes_while_it_runs_and_never_after

# FS13 (1.1b part 2a) a second running span of the same who is an error, not WhoBusy
ck '            if f.code == rusqlite::ErrorCode::ConstraintViolation && msg.contains("spans.who")' \
   '            if f.code == rusqlite::ErrorCode::ConstraintViolation && msg.contains("spans.nobody")' \
   open_span_refuses_a_second_running_span_of_the_same_who
# FS14 last_alive is written to an ended span (the trigger refuses: an error, not false)
ck '                "UPDATE spans SET last_alive = ?2 WHERE id = ?1 AND end_at IS NULL",' \
   '                "UPDATE spans SET last_alive = ?2 WHERE id = ?1", // knife' \
   alive_moves_last_alive_only_while_the_span_runs
# FS15 a span already ended is taken as closed again
ck '        if n != 1 {' \
   '        if n > 1 { // knife' \
   close_ends_a_span_once
# FS16 ended spans are listed as running
ck '            "{SPAN_SELECT} WHERE end_at IS NULL ORDER BY rowid"' \
   '            "{SPAN_SELECT} WHERE 1 = 1 ORDER BY rowid"' \
   open_spans_lists_only_running_spans
# FS17 a run's spans in time order: a clock moved back puts a later span first
ck '        let mut st = c.prepare(&format!("{SPAN_SELECT} WHERE run = ?1 ORDER BY rowid"))?;' \
   '        let mut st = c.prepare(&format!("{SPAN_SELECT} WHERE run = ?1 ORDER BY start_at"))?;' \
   spans_of_lists_a_runs_spans_in_the_order_written
# FS18 a chain refused half-way keeps what it wrote before the refusal
ck '            if w == SpanWrite::Done {' \
   '            if w != SpanWrite::NotOpen { // knife' \
   a_chain_writes_all_of_it_or_none
# FS19 a length below 0 is written as it came
ck '                c.ended.ms.max(0),' \
   '                c.ended.ms, // knife' \
   close_ends_a_span_once

# FS20 (18992 1.1 完成 L1) any UNIQUE failure read as a taken event id (lib.rs)
cl() { python3 -I scripts/knife.py crates/aib-store/src/lib.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --test store; }
cl '                    && msg.contains("events.event_id")' \
   '                    && !msg.is_empty() // knife' \
   another_unique_failure_is_not_a_taken_event_id

# FS0 the control: a change to a comment only must leave every flow test green (R18)
python3 -I - crates/aib-store/src/flow.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The temporary name a missing file is built under: ours alone, next to the real one."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FS0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aib-store", "--locked", "--lib", "flow::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test flow::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 22
print(f"KNIFE FS0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
