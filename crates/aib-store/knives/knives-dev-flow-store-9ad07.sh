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
# ---- 2.4.6 測的 AI (flow/testers.rs, flow/custom.rs) ----
ct() { python3 -I scripts/knife.py crates/aib-store/src/flow/testers.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::testers::tests::; }
cu() { python3 -I scripts/knife.py crates/aib-store/src/flow/custom.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::testers::tests::; }
cw() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::testers::tests::; }
# TSK1 the writer of a task is named to test it
ct '            if r.active && has_role_in(&tx, &r.item, &r.seat)? {' \
   '            if r.active && has_role_in(&tx, &r.item, &r.seat)? && false {' \
   a_task_has_one_tester_that_neither_writes_nor_reviews_it
# TSK2 the tester is named to review it
cw '            if r.active && testers::tester_in(&tx, &r.item)?.as_ref() == Some(&r.seat) {' \
   '            if false && testers::tester_in(&tx, &r.item)?.as_ref() == Some(&r.seat) {' \
   a_task_has_one_tester_that_neither_writes_nor_reviews_it
# TSK3 a word nobody knows is the writer's
ct '        Some(_) => None,' '        Some(_) => Some(Works::Writer),' \
   who_works_a_cell_is_what_its_version_says
# TSK4 the version given is not the one read
ct '            params![cell, version],' '            params![cell, version.min(1)],' \
   who_works_a_cell_is_what_its_version_says
# TSK5 a task its seat only tests is not one of its open tasks: the gate lets it past
cu '    named.extend(testers::tested_by_in(c, seat)?);' \
   '    named.extend(testers::tested_by_in(c, "")?);' \
   who_works_a_cell_is_what_its_version_says
# TSK6 a step into a test cell does not look at the place
cw '        testers::Enter::Waits(key) => return testers::hold_in(tx, w, key),' \
   '        testers::Enter::Waits(key) if w.after.is_none() => return testers::hold_in(tx, w, key), testers::Enter::Waits(_) => {}' \
   a_tester_has_one_task_at_a_time
# TSK7 a task said not ok keeps the place
ct '                let takes = s.works == Works::Tester && !waits && !said_no_in(c, &s.step)?;' \
   '                let takes = s.works == Works::Tester && !waits && !said_no_in(c, &s.key)?;' \
   a_tester_has_one_task_at_a_time
# TSK8 one that waits takes it
ct '                let waits = wait_in(c, &item)?.is_some_and(|w| w.step == s.step);' \
   '                let waits = wait_in(c, &item)?.is_some_and(|w| w.step == s.cell);' \
   a_tester_has_one_task_at_a_time
# TSK9 the 問你 before the cell takes no place
ct '    if let Some((target, id)) = guarded_at(cells, i) {' \
   '    if let Some((target, id)) = guarded_at(cells, i).filter(|_| false) {' \
   a_tester_has_one_task_at_a_time
# TSK10 another tester is named where the task stands, and it does not wait
ct '            if let Some(stand) = left.filter(|_| other) {' \
   '            if let Some(stand) = left.filter(|_| other && r.id.is_empty()) {' \
   another_tester_is_named_where_the_task_stands_and_it_waits
# TSK11 the name is kept when a span to end does not run
ct '            if other && chain_in(&tx, &leaves.close, &[])? != SpanWrite::Done {' \
   '            if other && chain_in(&tx, &leaves.close, &[])? != SpanWrite::Done && r.id.is_empty() {' \
   another_tester_is_named_where_the_task_stands_and_it_waits
# TSK12 the yes keeps no seat
cu '                "INSERT INTO guard_seats (step, seat, at) VALUES (?1, ?2, ?3)",' \
   '                "INSERT INTO guard_seats (step, seat, at) SELECT ?1, ?2, ?3 WHERE 1 = 0",' \
   a_yes_is_for_the_seat_that_worked_the_cell_then
# TSK13 a report does not look whose yes it was
cu '            if !testers::yes_is_to_in(&tx, &r.row.item, &r.row.step, &worker)? {' \
   '            if !testers::yes_is_to_in(&tx, &r.row.item, &r.row.step, &worker)? && false {' \
   a_yes_is_for_the_seat_that_worked_the_cell_then
# TSK14 a yes with no seat kept is anybody's
ct '        Some(None) => worker.works == Works::Writer,' \
   '        Some(None) => worker.works == Works::Writer || worker.seat.is_some(),' \
   a_yes_is_for_the_seat_that_worked_the_cell_then
# TSK15 a cell said not ok on a done is said ok on it
ct '    if failed_on_in(c, &r.step, done)? {' '    if failed_on_in(c, &r.step, done)? && false {' \
   a_done_said_not_ok_is_never_said_ok
# TSK16 a cell is entered again on the done it was said not ok on: the place is taken for good
ct '        if !left_out && failed_at_in(c, item, &key, Some(&cell), &done.id)? {' \
   '        if !left_out && failed_at_in(c, item, &key, Some(&cell), &done.id)? && false {' \
   a_done_said_not_ok_is_never_said_ok
# TSK17 no end to the dones said not ok
ct '        if dones_failed_in(c, item, &seat)? >= TESTED_DONES_MAX {' \
   '        if dones_failed_in(c, item, &seat)? > TESTED_DONES_MAX {' \
   a_done_said_not_ok_is_never_said_ok
# TSK17b (001c4 on 26759c2bf) the writer looked for as a span names it, so no done is ever counted
ct '    let writer = writer_in(c, item)?;' \
   '    let writer = writer_in(c, item)?.map(|w| format!("seat:{w}"));' \
   a_done_said_not_ok_is_never_said_ok
# TSK18 a file from before gets no tables
cw '    if from < V_TESTERS {' '    if from < V_TESTERS && from == 0 {' \
   a_version_26_file_gets_the_testers_tables
# TSK19 (afb95 L2) every task at a 問你 takes the place: two of them wait for each other
ct '                if takes && s.asked {' '                if takes && s.asked && s.step.is_empty() {' \
   two_tasks_at_one_ask_are_tested_one_after_the_other
# TSK20 (afb95 L2) the last one there has it, not the first
ct '                    if asked.as_ref().is_none_or(|(first, _)| at < *first) {' \
   '                    if asked.as_ref().is_none_or(|(first, _)| at > *first) {' \
   two_tasks_at_one_ask_are_tested_one_after_the_other
# TSK21 (afb95 L1) the seat looked at is not held to the one the yes is for
cu '            if g.checked.as_ref().is_some_and(|c| *c != read) {' \
   '            if g.checked.as_ref().is_some_and(|c| c.1 != read.1) {' \
   the_yes_is_for_the_seat_that_was_looked_at
# TSK22 (afb95 L1) nor the version its powers were held to
cu '            if g.checked.as_ref().is_some_and(|c| *c != read) {' \
   '            if g.checked.as_ref().is_some_and(|c| c.0 != read.0) {' \
   the_yes_is_for_the_seat_that_was_looked_at
# TSK23 (afb95 L1) with nobody to write the task, the yes is kept for nobody
cu '            let Some(seat) = worker.seat else {' \
   '            let Some(seat) = worker.seat.or(Some(String::new())) else {' \
   the_yes_is_for_the_seat_that_was_looked_at
# TSK25 (18992 on 0f92ae0ed M1) the step said not ok is said ok once there is a new done
ct '    if said_no_in(c, &r.step)? {' '    if said_no_in(c, &r.step)? && done.is_empty() {' \
   a_done_said_not_ok_is_never_said_ok
# TSK26 (aeb5c on 0f92ae0ed L3) a report is kept as about a done nobody tested
ct '    if done_tested_in(c, &r.item, &r.step)?.as_deref() != Some(done) {' \
   '    if done_tested_in(c, &r.item, &r.step)?.is_none() {' \
   a_report_is_not_about_a_done_filed_after_the_step
# TSK28 (18992 on 0f92ae0ed L1) another is named while the place does not read
ct '                Standing::Unread if other => {' \
   '                Standing::Unread if other && r.id.is_empty() => {' \
   the_place_is_by_the_version_that_counts_there
# TSK29 (R25) a place that does not read is free
ct '            Standing::Unread => true,' '            Standing::Unread => false,' \
   the_place_is_by_the_version_that_counts_there
# TSK24 (做法 r11 §2) a wait asked for again as it was begins anew: its turn is lost
ct '        if same == (&w.step, &w.done, &w.to, &w.why) {' \
   '        if same == (&w.step, &w.done, &w.to, &w.why) && w.id.is_empty() {' \
   a_task_with_no_room_waits_where_it_stands
# TSK31 (18992 on 2e77ccee8 N4) a report is taken where the task waits
ct '    let waits = wait_in(c, item)?.is_some_and(|w| w.step == step);' \
   '    let waits = wait_in(c, item)?.is_some_and(|w| w.step == step && w.id.is_empty());' \
   a_task_with_no_room_waits_where_it_stands
# TSK32 the wait is not over with the step
ct '        end_wait_in(tx, &open.id, "went", at)?;' \
   '        if at.is_empty() { end_wait_in(tx, &open.id, "went", at)?; }' \
   another_tester_is_named_where_the_task_stands_and_it_waits
# TSK33 (18992 on 2e77ccee8 N3) the time of the tester before begins
ct '    Ok(if w.open.iter().all(its) {' '    Ok(if w.open.iter().all(its) || !w.open.is_empty() {' \
   a_step_planned_for_the_tester_before_is_not_written
# TSK34 one said not ok waits for a tester
ct '                    (!waits && !said_no_in(&tx, &s.step)?).then_some(s)' \
   '                    (!waits && !said_no_in(&tx, &s.key)?).then_some(s)' \
   a_task_that_waits_keeps_its_turn_when_its_tester_changes
# TSK35 a done tested from the start is taken for one that goes on
ct '    let again = w.tested.is_some();' \
   '    let again = w.tested.is_some() && s.ticket.is_some();' \
   a_task_with_no_room_waits_where_it_stands
# TSK36 (afb95 on r11 L1) a yes is taken where the task waits, past those before it
cu '            if let Some(why) = testers::waits_here_in(&tx, &g.item, &g.guard_step)? {' \
   '            if let Some(why) = testers::waits_here_in(&tx, &g.item, &g.by)? {' \
   a_yes_is_not_taken_where_the_task_waits
# TSK37 (afb95 on r11 L5) what was said of a done before is told of the one after it
ct '        if !failed_on_in(&tx, &at.step, &done.id)? {' \
   '        if !failed_on_in(&tx, &at.step, &done.id)? && done.id.is_empty() {' \
   a_yes_is_not_taken_where_the_task_waits

# TSK38 (afb95 on 5b0e160f4 M1) any step goes on where a done waits to be tested
cw '    if testers::kept_here_in(tx, w)? {' \
   '    if testers::kept_here_in(tx, w)? && w.step.id.is_empty() {' \
   nothing_goes_past_a_done_that_waits_to_be_tested
# TSK39 the step of the done before goes in for the one after it
ct '        return Ok(latest_done_in(tx, &s.item)?.map(|d| d.id) != w.tested);' \
   '        return Ok(latest_done_in(tx, &s.item)?.is_none());' \
   nothing_goes_past_a_done_that_waits_to_be_tested
# TSK40 nor does it go back to the writing
ct '    Ok(!to.is_some_and(|c| matches!(c.kind.as_str(), "code" | "plan")))' \
   '    Ok(!to.is_some_and(|c| matches!(c.kind.as_str(), "no_kind")))' \
   nothing_goes_past_a_done_that_waits_to_be_tested
# TSK41 (18992 on 5b0e160f4 L1) a wait is kept for the 問你, not for the cell it is before
ct $'        to,\n        seat: tester_in(tx, &s.item)?,' \
   $'        to: if to.is_empty() { to } else { s.to_cell.clone() },\n        seat: tester_in(tx, &s.item)?,' \
   a_wait_is_the_same_one_whoever_writes_it
# TSK42 (afb95 N2, 18992 N2 on 5b0e160f4) a naming planned on another tester or step is kept
ct '            if now != leaves.seat || last_step_in(&tx, &r.item)? != leaves.step {' \
   '            if now != leaves.seat && last_step_in(&tx, &r.item)? != leaves.step {' \
   a_wait_is_the_same_one_whoever_writes_it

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

# TSK30 (TST14; afb95 on 2e77ccee8 N2) a yes with no room left is only a step that moved
cu '            if let Some(why) = room.refused() {' \
   '            if let Some(why) = room.refused().filter(|_| room == testers::Room::Busy) {' \
   a_yes_on_a_done_that_failed_says_so

cn() { python3 -I scripts/knife.py crates/aib-store/src/flow/not_runs.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::testers::tests::; }
# TNK1 (2.4.6 §5) a word ahead stands though the cell is another by now
cn '                latest_in(c, &p.custom)?.is_some_and(|v| v.version == *version)' \
   '                latest_in(c, &p.custom)?.is_some_and(|v| v.version >= *version)' \
   a_word_ahead_is_for_the_first_done_after_it
# TNK2 a word is for every done after it
cn '        "{select} WHERE item = ?1 AND done IS ?2 ORDER BY rowid"' \
   '        "{select} WHERE item = ?1 AND (done IS ?2 OR 1 = 1) ORDER BY rowid"' \
   a_word_ahead_is_for_the_first_done_after_it
# TNK3 what was taken back holds
cn '    out.retain(|o| o.on);' '    out.retain(|o| o.on || !o.id.is_empty());' \
   a_word_ahead_is_for_the_first_done_after_it
# TNK4 a word of a done that is not the latest is kept
cn '            if last_step_in(&tx, &r.item)? != w.leaves.step || done.as_ref() != r.done() {' \
   '            if last_step_in(&tx, &r.item)? != w.leaves.step || (done.as_ref() != r.done() && done.is_none()) {' \
   a_word_ahead_is_for_the_first_done_after_it
# TNK5 (§6) one that failed and goes on is said not to have run
cn '    if let Some((r, _)) = on.filter(|(r, _)| r.result != REPORT_OK) {' \
   '    if let Some((r, _)) = on.filter(|(r, _)| r.result != REPORT_OK && word.is_none()) {' \
   what_came_of_a_cell_is_one_of_five
# TNK6 what was said of an earlier done is the latest one's
cn '    let on = on.find(|(_, d)| latest.is_some() && *d == latest);' \
   '    let on = on.find(|(_, d)| latest.is_some() || *d == latest);' \
   what_came_of_a_cell_is_one_of_five
# TNK7 (§5) a step planned before the word goes into the cell
ct '    if out.iter().any(|n| n.cell == key) {' \
   '    if out.iter().any(|n| n.cell == key && n.id.is_empty()) {' \
   no_step_goes_into_a_cell_left_out
# TNK11 a word is kept on a cell that is the writer's by now
cn '            if cell.and_then(|v| works_of(&v.body_json)) != Some(Works::Tester) {' \
   '            if cell.and_then(|v| works_of(&v.body_json)).is_none() {' \
   a_word_is_not_kept_on_a_cell_no_tester_works
# TNK8 a word on a cell is of any other that is given its key
cn '    custom_id_of(cells, key) == Some(custom)' \
   '    custom_id_of(cells, key).is_some_and(|c| c == custom || !c.is_empty())' \
   what_was_said_of_a_cell_is_not_of_another_by_its_key
# TNK9 so is a report
cn ' AND r.cell = ?3 ORDER BY r.rowid' ' AND (r.cell = ?3 OR 1 = 1) ORDER BY r.rowid' \
   what_was_said_of_a_cell_is_not_of_another_by_its_key
# TNK12 one said not ok keeps the next cell given its key from being gone into
ct ' AND (?4 IS NULL OR r.cell = ?4))' ' AND (?4 IS NULL OR r.cell != ?4 OR 1 = 1))' \
   what_was_said_of_a_cell_is_not_of_another_by_its_key
# TNK10 a step goes past a cell that is run after all
ct '    if !w.over.iter().all(|k| out.iter().any(|n| n.cell == *k)) {' \
   '    if !w.over.iter().all(|k| k.is_empty() || out.iter().all(|n| n.cell == *k)) {' \
   no_step_goes_past_a_cell_that_is_run_after_all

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
