#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 乙段 3.4 其餘, stuck on a resource (做法 r3 §1-§4; 18992 r1 0M3L2N, aeb5c r3, afb95
# 安全 r2): the heat, the queues, urgent and the coordinators, the 30-minute ask and the bypasses
# in crates/aibd/src/dev_flow_queue.rs; the cleaning in crates/aibd/src/dev_flow_clean.rs (and
# its acts in dev_flow_queue.rs); the version 11 tables in crates/aib-store/src/flow.rs; the
# page's 卡在資源上 in apps/web/dist/dev-flow.js. The design's five cleaning knives are here as
# cleaned_through_link DRS24, workdir_swapped DRS25, cleaned_outside DRS26, cleaned_busy DRS28,
# seat_cleaned DRS30. Run from the repo root; this file, knives-dev-flow-resource-more-9ad07.sh,
# is picked up by the crate-knives job (job rust, the default) like knives-dev-flow-resource-9ad07.sh.
# Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kq() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_queue.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_queue::tests::; }
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_clean.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_clean::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }

# DRS1 (afb95 r1 L1) a seat not on the coordinator list marks a task urgent
kq '        if !coordinator(&q.db, s)? {' \
   '        if !coordinator(&q.db, s)? && false {' \
   urgent_by_other_seat
# DRS2 (afb95 r1 L1, the other way) a seat the person put on the list is refused too
kq '    Ok(list.iter().any(|s| s == seat))' \
   '    Ok(list.iter().any(|s| s == seat) && false)' \
   urgent_by_coordinator
# DRS3 (afb95 r1 L1) a seat sets the coordinator list itself
kq '        (QueueAct::CoordinatorsSet, By::Page(k)) => coordinators_answer(q, k, body, now),' \
   '        (QueueAct::CoordinatorsSet, By::Page(k) | By::Seat(k)) => coordinators_answer(q, k, body, now),' \
   seat_sets_coordinators
# DRS4 (aeb5c L1) a seat that stopped keeps its place: the next one never gets the turn
kq '    let ended = |p: &&Place| gone(p.seat.as_str(), p.task.as_str());' \
   '    let ended = |p: &&Place| gone(p.seat.as_str(), p.task.as_str()) && false;' \
   a_stopped_seat_loses_its_place_and_the_next_gets_the_turn
# DRS5 (aeb5c r1 M1) the class kept carries the command's text
kq '                return Some(*c);' \
   '                return Some(Box::leak(format!("{c} {command}").into_boxed_str()));' \
   bypass_keeps_no_command_text
# DRS6 (§2) the seat holding the build place running cargo is counted as a bypass
kq '        if q.builds(seat) {' \
   '        if q.builds(seat) && false {' \
   a_build_place_holder_running_cargo_is_no_bypass
# DRS7 (afb95 r1 L1) a seat not on the list joins as urgent
kq '    if b.urgent && !coordinator(&q.db, seat)? {' \
   '    if b.urgent && !coordinator(&q.db, seat)? && false {' \
   urgent_by_other_seat
# DRS8 (§2) a seat named on no task of the flow takes a place
kq '    if !named(Role::Write)?.contains(&seat_s) && !named(Role::Review)?.contains(&seat_s) {' \
   '    if !named(Role::Write)?.contains(&seat_s) && !named(Role::Review)?.contains(&seat_s) && false {' \
   the_first_to_join_gets_the_turn_and_the_second_waits_one_behind
# DRS9 (§2) a seat takes a second place
kq '            if qs.place(seat).is_some() {' \
   '            if qs.place(seat).is_some() && false {' \
   the_first_to_join_gets_the_turn_and_the_second_waits_one_behind
# DRS10 (§3, aeb5c L2) overheated, the next one gets the turn all the same
kq '        if hot(&next.host) {' \
   '        if hot(&next.host) && false {' \
   overheated_nobody_gets_a_turn_until_two_cool_reads
# DRS11 (§3, aeb5c L3) one cool read is enough
kq 'pub const COOL_READS: u32 = 2;' \
   'pub const COOL_READS: u32 = 1;' \
   overheated_nobody_gets_a_turn_until_two_cool_reads
# DRS12 (§3, aeb5c L3) reads a minute apart count as two
kq '                if c.hot && timer && now.saturating_sub(c.last_ms) >= COOL_GAP_MS {' \
   '                if c.hot && timer && now.saturating_sub(c.last_ms) >= 0 {' \
   overheated_nobody_gets_a_turn_until_two_cool_reads
# DRS13 (§1) T2 3 (很熱) is said as 過熱
kq '        3 => Some("very_hot"),' \
   '        3 => Some("hot"),' \
   the_heat_is_a_level_and_no_guard_is_cannot_check
# DRS14 (§1, R25 the other way) no guard running is taken as overheated (anchor and replacement
# are two lines each, $'…': verified by hand, as FRW13)
kq $'            HeatRead::Unsupported | HeatRead::NotRunning => {\n                c.hot = false;' \
   $'            HeatRead::Unsupported | HeatRead::NotRunning => {\n                c.hot = true;' \
   the_heat_is_a_level_and_no_guard_is_cannot_check
# DRS15 (18992 L2) a turn written is not read back: aibd started again gives it again
kq '                (p.turn, p.asked, p.since_ms, p.turn_ms) = (true, false, r.at_ms, r.at_ms);' \
   '                (p.turn, p.asked, p.since_ms, p.turn_ms) = (false, false, r.at_ms, r.at_ms);' \
   a_restart_works_the_same_queue_out_and_gives_no_turn_twice
# DRS16 (§4) a seat waiting is asked at every wake, not once
kq '    for p in q.places.iter().filter(|p| !p.asked) {' \
   '    for p in q.places.iter() {' \
   thirty_minutes_waiting_asks_once_and_an_answer_waits_thirty_more
# DRS17 (§4) asked after an hour, not 30 minutes
kq 'pub const WAIT_ASK_MS: i64 = 30 * 60 * 1000;' \
   'pub const WAIT_ASK_MS: i64 = 60 * 60 * 1000;' \
   thirty_minutes_waiting_asks_once_and_an_answer_waits_thirty_more
# DRS18 (§2) about how long, said after two turns
kq 'pub const MEDIAN_LEAST: usize = 3;' \
   'pub const MEDIAN_LEAST: usize = 2;' \
   a_queue_says_about_how_long_only_after_three_turns
# DRS19 (§2 急件) the seat that gave its place up for an urgent task goes to the back
kq '                (p.turn, p.stop_asked, p.front, p.asked) = (false, false, true, false);' \
   '                (p.turn, p.stop_asked, p.front, p.asked) = (false, false, false, false);' \
   urgent_asks_the_holder_to_stop_and_the_stopped_one_stands_first_again
# DRS20 (§2 急件) the holder is asked to stop again at every urgent mark
kq '            Some(h) if next.urgent && !h.urgent && !h.stop_asked => {' \
   '            Some(h) if next.urgent && !h.urgent => {' \
   urgent_asks_the_holder_to_stop_and_the_stopped_one_stands_first_again

# DRS21 (18992 L2) a queue write over a change another made first is kept (the stale check gone)
ks '            if last_queue_id_in(&tx)? != after {' \
   '            if last_queue_id_in(&tx)?.is_some() && after.is_none() && false {' \
   the_queue_is_its_events_and_a_version_6_file_gets_the_five_tables
# DRS22 (R10) cleanups not append-only: no triggers made for it at version 11 (two lines, $'…':
# verified by hand)
ks $'        cols: CLEANUP_COLS,\n        key: "id = NEW.id",\n        since: V_RESOURCE_MORE,' \
   $'        cols: CLEANUP_COLS,\n        key: "id = NEW.id",\n        since: V_RESOURCE_MORE + 1,' \
   the_queue_is_its_events_and_a_version_6_file_gets_the_five_tables
# DRS23 (R10) the version 11 step is not taken: a version 6 file gets no queue tables
ks '    if from < V_RESOURCE_MORE {' \
   '    if from < V_RESOURCE_MORE && from == 0 {' \
   the_queue_is_its_events_and_a_version_6_file_gets_the_five_tables

# DRS24 (afb95 r2 M1, the design's cleaned_through_link) a folder is opened through a link: the
# cleaning walks into the folder a link under target leads to and deletes what is there
kc '        OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC' \
   '        OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_CLOEXEC' \
   cleaned_through_link
# DRS25 (afb95 r2 M1, workdir_swapped) the folder's device and inode are not compared
kc '        if id_of(&st) != *id {' \
   '        if id_of(&st) != *id && false {' \
   workdir_swapped
# DRS26 (afb95 r2 M1, cleaned_outside) a folder not under <data>/seat-work is taken
kc '    crate::seats::work_cwd_ok(cwd, root)?;' \
   '    let _ = crate::seats::work_cwd_ok(cwd, root);' \
   cleaned_outside
# DRS27 (afb95 r2 M1, cleaned_outside) the home folder is taken
kc '    if real.parent().is_none() || home.as_deref() == Some(real.as_path()) {' \
   '    if real.parent().is_none() || home.as_deref().is_some_and(|_| false) {' \
   cleaned_outside
# DRS28 (18992 L3, cleaned_busy) a program in the folder does not stop the confirm
kq '    let busy = crate::dev_flow_clean::busy(&real, (q.clean.procs)().as_deref());' \
   '    let busy = false && crate::dev_flow_clean::busy(&real, (q.clean.procs)().as_deref());' \
   cleaned_busy
# DRS29 (R25, cleaned_busy) programs not read count as none running (the act's test runs the
# rule in dev_flow_clean.rs)
python3 -I scripts/knife.py crates/aibd/src/dev_flow_clean.rs \
   '    procs.is_none_or(|ps| ps.iter().any(under))' \
   '    procs.is_some_and(|ps| ps.iter().any(under))' \
   --expect-fail cleaned_busy \
   -- cargo test -p aibd --locked --lib dev_flow_queue::tests::
# DRS30 (afb95 r1, seat_cleaned) a seat's token confirms a cleaning
kq '        (QueueAct::CleanConfirm, By::Page(k)) => clean_confirm_answer(q, k, body, now),' \
   '        (QueueAct::CleanConfirm, By::Page(k) | By::Seat(k)) => clean_confirm_answer(q, k, body, now),' \
   seat_cleaned
# DRS31 (afb95 r2 N2) a list is confirmed twice
kq '    if !q.db.cleanups_of(&list.id).map_err(read_failed)?.is_empty() {' \
   '    if false && !q.db.cleanups_of(&list.id).map_err(read_failed)?.is_empty() {' \
   nothing_goes_before_the_confirm_and_the_confirm_cleans_once
# DRS32 (afb95 r2 N2) a list is good for 20 minutes
python3 -I scripts/knife.py crates/aibd/src/dev_flow_clean.rs \
   'pub const LIST_TTL_MS: i64 = 10 * 60 * 1000;' \
   'pub const LIST_TTL_MS: i64 = 20 * 60 * 1000;' \
   --expect-fail a_list_older_than_ten_minutes_is_refused \
   -- cargo test -p aibd --locked --lib dev_flow_queue::tests::
# DRS33 (§4) a seat named on no task gets a list
kq '    if !q.db.seat_named(&b.seat_id).map_err(read_failed)? {' \
   '    if false && !q.db.seat_named(&b.seat_id).map_err(read_failed)? {' \
   a_folder_not_a_work_seat_own_is_not_listed
# DRS34 (r3 L4) a name not in the table is cleaned
kc '    NAMES.contains(&name).then(|| name.split('"'"'/'"'"').collect())' \
   '    Some(name.split('"'"'/'"'"').collect())' \
   a_name_not_in_the_table_is_left
# DRS35 (afb95 r2 M1) a step that is a link is listed (followed)
kc '        if !aib_sys::fileid::of(&p, false).is_ok_and(|f| f.dir) {' \
   '        if !aib_sys::fileid::of(&p, true).is_ok_and(|f| f.dir) {' \
   a_step_that_is_a_link_is_not_walked
# DRS36 (afb95 r1 L1) the confirm on Windows (the clean says not_yet_windows_verified) answers
# 200 as if cleaned
kq '    if stopped == Some(NotClean::NotYetWindows) {' \
   '    if stopped == Some(NotClean::NotYetWindows) && false {' \
   a_clean_not_yet_verified_keeps_nothing
# DRS37 (afb95 r1 N1) a program showing the folder another way (a link, /var) is not busy
kc '    let under = |p: &PathBuf| p.starts_with(folder) || real(p);' \
   '    let under = |p: &PathBuf| p.starts_with(folder) || (real(p) && false);' \
   a_program_seen_by_another_path_is_busy
# DRS38 (aeb5c r1 L2, 做法 r3 L1) a holder whose work ended interrupted (aibd started again) is
# not taken as stopped: the queue waits on it for ever
kq '    last == Some(SpanKind::Interrupted)' \
   '    last == Some(SpanKind::Interrupted) && false' \
   after_a_restart_a_holder_whose_work_was_interrupted_lets_the_next_go
# DRS40 (aeb5c r2 N1) gone_by does not ask work_interrupted: a holder interrupted before the
# restart keeps its place (red at holder_kept_the_place)
kq '    if (ended || work_interrupted(db, seat, task)) && !live(seat) {' \
   '    if (ended || (false && work_interrupted(db, seat, task))) && !live(seat) {' \
   after_a_restart_a_holder_whose_work_was_interrupted_lets_the_next_go
# DRS39 (aeb5c r1 N4, §4 清完接上) a confirm that freed space does not have the space wait look again
kq '    if freed > 0 {' \
   '    if freed > 0 && false {' \
   a_confirm_that_frees_space_has_the_space_wait_look_again
# DRS41 (18992 r1 M1) a build queue never empty starves the merge waiting on its machine
kq '                if next.lane == BUILD && merge_first.contains(&next.host) {' \
   '                if next.lane == BUILD && merge_first.contains(&next.host) && false {' \
   a_merge_goes_before_new_builds
# DRS42 (18992 r1 L1) a turn held too long is never asked about
kq '    let mut wait = WAIT_ASK_MS;' \
   '    let mut wait = if p.turn { i64::MAX } else { WAIT_ASK_MS };' \
   a_turn_held_too_long_is_asked_once_and_the_page_can_let_it_go
# DRS43 (18992 r1 L1) the page's release is kept as an answer only: the turn stays held
kq '        let kind = if word == RELEASE { Q_RELEASE } else { Q_ANSWERED };' \
   '        let kind = if false { Q_RELEASE } else { Q_ANSWERED };' \
   a_turn_held_too_long_is_asked_once_and_the_page_can_let_it_go
# DRS44 (18992 r1 L1) a held turn takes a wait's answers (換機器 on a turn)
kq '        if !fits.contains(&word) {' \
   '        if !fits.contains(&word) && false {' \
   a_turn_held_too_long_is_asked_once_and_the_page_can_let_it_go
# DRS45 (18992 r1 ③) about how long reads every turn ever finished, not the last MEDIAN_LAST
kq '                    if last.len() > MEDIAN_LAST {' \
   '                    if last.len() > MEDIAN_LAST && false {' \
   about_how_long_reads_only_the_last_turns_of_many
# DRS46 (18992 r1 ⑥) another seat reads what an AI said in words
kq '                let open = seat.is_none_or(|s| s == p.seat);' \
   '                let open = seat.is_none_or(|_| true);' \
   another_seat_reads_what_an_ai_said_as_a_hash_only
# DRS47 (18992 r1 ⑥, the other way) the seat itself reads its own words as a hash too
kq '                let open = seat.is_none_or(|s| s == p.seat);' \
   '                let open = seat.is_none();' \
   another_seat_reads_what_an_ai_said_as_a_hash_only
# DRS48 (afb95 3.4 r2 N) a caller with no token reads what an AI said in words, as the page
kq '        Caller::Anonymous => Some(String::new()),' \
   '        Caller::Anonymous => None,' \
   no_token_reads_what_an_ai_said_as_a_hash_only

# DRSP1 (R16) the page reads 卡在資源上 on nothing the stream says
python3 -I scripts/knife.py apps/web/dist/dev-flow.js \
   '          if (resEvent(blk)) pokeRes();' \
   '          // knife: resEvent(blk) not read' \
   --expect-fail the_page_reads_the_resources_on_events_and_sends_the_page_acts \
   -- cargo test -p aibd --locked --lib dev_flow_queue::tests::

# DRS0 the control: a change to a comment only must leave every test these knives use green (R18):
# dev_flow_queue's, dev_flow_clean's and aib-store's flow tests
python3 -I - crates/aibd/src/dev_flow_queue.rs crates/aibd/src/dev_flow_clean.rs crates/aib-store/src/flow.rs <<'PY'
import subprocess, sys
queue, clean, flow = sys.argv[1], sys.argv[2], sys.argv[3]
marks = [(queue, "/// One cleaning at a time (a list is confirmed once)."),
         (clean, "/// The Windows way has not run on a Windows machine."),
         (flow, "/// One row of `cleanups`: one entry of a list, deleted or left (`result`), and its size.")]
origs = {}
for f, old in marks:
    origs[f] = open(f, encoding="utf-8").read()
    if origs[f].count(old) != 1:
        print("KNIFE DRS0 control: pattern not found once; nothing changed"); sys.exit(2)
runs = [(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_"],
         ["test dev_flow_queue::tests::", "test dev_flow_clean::tests::"], [32, 9]),
        (["cargo", "test", "-p", "aib-store", "--locked", "--lib", "flow::tests::"],
         ["test flow::tests::"], [40])]
ok = True
try:
    for f, old in marks:
        open(f, "w", encoding="utf-8").write(origs[f].replace(old, old + " (control)", 1))
    for cmd, prefixes, leasts in runs:
        p = subprocess.run(cmd, capture_output=True, text=True)
        out = p.stdout + p.stderr
        for prefix, least in zip(prefixes, leasts):
            ran = sum(1 for ln in out.splitlines() if ln.startswith(prefix) and ln.rstrip().endswith("ok"))
            good = p.returncode == 0 and ran >= least
            print(f"KNIFE DRS0 control {prefix.split()[1]}: {'GREEN' if good else 'RED'} rc={p.returncode} ran_ok={ran}")
            ok = ok and good
finally:
    for f, _ in marks:
        open(f, "w", encoding="utf-8").write(origs[f])
sys.exit(0 if ok else 1)
PY
