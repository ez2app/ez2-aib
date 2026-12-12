#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.4.5 持輪過久通知統籌席 (做法 r2 §8; afb95 r2 0M0L1N, aeb5c r2 通過, 18992 r2 0M0L1N): a turn
# held long with someone waiting, told to the coordinator list once a turn and a seat, and let go by
# the page or a coordinator seat, in crates/aibd/src/dev_flow_queue.rs; the page's 持輪過久 and 放掉它
# in apps/web/dist/dev-flow.js. Run from the repo root; this file, knives-dev-flow-held-9ad07.sh, is
# picked up by the crate-knives job (job rust, the default) like knives-dev-flow-resource-more-9ad07.sh.
# Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings (a variable a mutant
# leaves unread is read with `let _ =`).
# DHL17 is the design's 「核與寫不同交易」: the check is made on a read of its own and the write is
# another (afb95 r2 N1, aeb5c r2 N1); its test makes another write at the point between the two (the
# cfg(test) hook Queue::between) and asks whether it landed there; the_let_go_check_and_write_are_
# one_transaction also reads it from the code (as 3.4's one_open_at_a_time).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kq() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_queue.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_queue::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# DHL1 (§1, aeb5c r1 L1) the held time counts from when the seat joined, not from its turn
kq '                (p.turn_ms, p.turn_id, p.held) = (r.at_ms, Some(r.id.clone()), None);' \
   '                (p.turn_ms, p.turn_id, p.held) = (p.since_ms, Some(r.id.clone()), None);' \
   a_turn_held_30_minutes_with_someone_waiting_tells_each_coordinator_once
# DHL2 (§1) nobody waiting is not looked at: a turn held long alone is told of
kq '        if waiting_on(q, p) == 0 {' \
   '        if waiting_on(q, p) == usize::MAX {' \
   nobody_waiting_tells_nobody_until_someone_joins
# DHL3 (§1, 18992 r1 N4) the median is not read: 30 minutes for every queue
kq '    let mins = median.map_or(HELD_LEAST_MIN, |m| m.saturating_mul(HELD_MEDIANS));' \
   '    let mins = median.map_or(HELD_LEAST_MIN, |_| HELD_LEAST_MIN);' \
   the_line_is_twice_the_median_when_that_is_longer
# DHL4 (§1, aeb5c r1 N1) at the line itself nothing is told (>= made >)
kq '        if now >= at {' \
   '        if now > at {' \
   a_turn_held_30_minutes_with_someone_waiting_tells_each_coordinator_once
# DHL5 (§2, 18992 r1 N1, r2 N1) the held_long's id is not the turn's: a turn is told of again and again
kq '                        row.id = held_id(turn);' \
   '                        let _ = (turn, &mut row);' \
   a_turn_held_30_minutes_with_someone_waiting_tells_each_coordinator_once
# DHL23 (18992 r2 N1) the held_long's id has a `:` (held:<turn id>): no id id_ok takes
kq '    format!("{QUEUE_ID_PREFIX}held_{rest}")' \
   '    let _ = rest; format!("held:{turn}")' \
   a_turn_held_30_minutes_with_someone_waiting_tells_each_coordinator_once
# DHL6 (§2, 18992 r1 L1) the send key names no seat: the second coordinator's note is taken as sent
kq '            let key = format!("{HELD_KEY_PREFIX}{}:{s}", r.id);' \
   '            let key = format!("{HELD_KEY_PREFIX}{}", r.id);' \
   a_turn_held_30_minutes_with_someone_waiting_tells_each_coordinator_once
# DHL7 (§2, 18992 r1 L2) a note written and lost to a stop is not sent again at start or switch on
kq '            if q.place(&r.seat).is_some_and(this_turn) {' \
   '            if q.place(&r.seat).is_some_and(this_turn) && false {' \
   a_held_note_a_stop_lost_is_sent_at_start_and_on_switch_on_once
# DHL8 (§2, 5b560 D1-A) nobody on the list: the person is asked instead
kq '        if to.is_empty() {' \
   '        if to.is_empty() { self.ask(r, false);' \
   no_coordinator_tells_nobody_and_asks_nobody
# DHL9 (§2, aeb5c r2 N2) a coordinator that stopped is told all the same
kq '        let to: Vec<String> = others.filter(|s| !(self.gone)(s.as_str(), "")).collect();' \
   '        let to: Vec<String> = others.filter(|s| !(self.gone)(s.as_str(), "") || true).collect();' \
   a_stopped_coordinator_is_skipped_and_not_retried
# DHL10 (§1, 18992 r1 L3) an overheated queue's turn is told of (and the timer wakes for it)
kq '        if hot(&p.host) {' \
   '        if hot(&p.host) && false {' \
   an_overheated_queue_tells_nobody_and_wakes_nobody
# DHL11 (§4, 18992 r1 L3) the timer's due does not ask held_due: it never wakes at the line
kq '        let held = held_due(&q, &mins, &is_hot)' \
   '        let held = { let _ = (&q, &mins, &is_hot); Vec::<(String, i64)>::new() }' \
   due_wakes_at_the_held_line_only_while_someone_waits
# DHL12 (§1, 18992 r1 N2) a merge's turn counts only its merge queue (the build queue it holds not)
kq '    let also = (p.lane == MERGE).then(|| (BUILD.to_owned(), p.host.clone()));' \
   '    let also = (p.lane == MERGE && false).then(|| (BUILD.to_owned(), p.host.clone()));' \
   a_merge_turn_counts_the_build_queue_and_its_own_median
# DHL13 (§3) a seat not on the coordinator list lets a turn go
kq '            if !seen.coordinators.iter().any(|c| c == s) {' \
   '            if !seen.coordinators.iter().any(|c| c == s) && false {' \
   a_coordinator_lets_a_held_turn_go
# DHL14 (§3, afb95 r1 N1) held's kind is not checked: a turn's own row is taken
kq '        let aibd_wrote = |h: &&QueueRow| h.kind == Q_HELD_LONG && h.wrote_by == AIBD;' \
   '        let aibd_wrote = |h: &&QueueRow| h.wrote_by == AIBD;' \
   let_go_takes_only_a_held_long_aibd_wrote
# DHL15 (§3, afb95 r1 N1) who wrote the held_long is not checked
kq '        let aibd_wrote = |h: &&QueueRow| h.kind == Q_HELD_LONG && h.wrote_by == AIBD;' \
   '        let aibd_wrote = |h: &&QueueRow| h.kind == Q_HELD_LONG;' \
   let_go_takes_only_a_held_long_aibd_wrote
# DHL16 (§3, aeb5c r1 L3) the turn is not checked: the seat's new place is let go
kq '        let same = |p: &&Place| p.turn && p.held.as_deref() == Some(h.id.as_str());' \
   '        let same = |p: &&Place| p.seat == h.seat;' \
   a_let_go_of_a_turn_no_longer_held_is_refused
# DHL17 (§3, afb95 r1 N2, r2 N1) the check and the write in different transactions: read on its own,
# written by another write
kq '    let got = q.db.let_go_in_one(held, decide);' \
   '    let got = q.db.let_go_seen(held).map(|seen| match decide(&seen) { Ok(out) => q.db.add_queue_events(vec![out.0.clone()], seen.last.clone()).map(|_| Ok(out)), Err(no) => Ok(Err(no)) }).and_then(|r| r);' \
   nothing_lands_between_the_let_go_check_and_its_write
# DHL18 (§3, 18992 r1 N3a) Queues::apply skips a let_go: the seat keeps the turn
kq '            (Q_LET_GO, Some(i)) => {' \
   '            (Q_LET_GO, Some(i)) if i == usize::MAX => {' \
   a_coordinator_lets_a_held_turn_go
# DHL19 (§3, 18992 r1 N3b) a turn let go is counted in the median
kq '                let counted = r.kind != Q_LET_GO;' \
   '                let counted = true;' \
   a_turn_let_go_is_not_in_the_median
# DHL20 (§3) the seat let go is stopped (its AI must not be)
kq '        self.call.note(&r.seat, &text, &key);' \
   '        seat_stopped(&r.seat); self.call.note(&r.seat, &text, &key);' \
   a_coordinator_lets_a_held_turn_go
# DHL21 (§3, afb95 r1 L1) no dev_flow.queue.let_go: who let it go is seen nowhere
kq '        self.append(id, QUEUE_LET_GO, &r.at, payload);' \
   '        let _ = (id, payload, QUEUE_LET_GO);' \
   a_coordinator_lets_a_held_turn_go
# DHL22 (§2, R32) the note carries the task's name, an AI's or the person's words
kq '        let task = &r.task;' \
   '        let task = &self.db.item(&r.task).ok().flatten().map_or(r.task.clone(), |i| i.name);' \
   the_held_note_is_ids_and_numbers_only

# DHLP1 (§6, aeb5c r1 L5) 放掉它 sends at once, without asking in the row first
kp '    } else bs.appendChild(btn(W.q_letgo, () => { RES.letGoAsk = h.held_id; drawRes(); }));' \
   '    } else bs.appendChild(btn(W.q_letgo, () => letGo(h.held_id)));'
# DHLP2 (§6) 取消 sends too
kp "      bs.appendChild(btn(W.cancel, () => { RES.letGoAsk = ''; drawRes(); }));" \
   '      bs.appendChild(btn(W.cancel, () => letGo(h.held_id)));'
# DHLP3 (§6, aeb5c r1 L5) 放掉它 is drawn for an aibd whose version does not list the act
kp "  const canLetGo = () => Array.isArray(RES.acts) && RES.acts.includes('dev_flow_queue_let_go');" \
   '  const canLetGo = () => true;'

# DHL0 the control: a change to a comment only must leave every test these knives use green (R18):
# dev_flow_queue's (31 before 3.4.5, 52 with it), aib-store's flow tests and the page's
python3 -I - crates/aibd/src/dev_flow_queue.rs crates/aib-store/src/flow.rs apps/web/dist/dev-flow.js <<'PY'
import subprocess, sys
queue, flow, page = sys.argv[1], sys.argv[2], sys.argv[3]
marks = [(queue, "/// The places waiting on `p`'s turn: its queue's, and for a merge its machine's build queue's"),
         (flow, "/// A let_go's reads as `c` sees them ([`LetGoSeen`])."),
         (page, "  // 3.4.5:被放掉的輪,寫是誰放掉的(頁面是「你」,AI 用它的任務稱呼)")]
origs = {}
for f, old in marks:
    origs[f] = open(f, encoding="utf-8").read()
    if origs[f].count(old) != 1:
        print("KNIFE DHL0 control: pattern not found once; nothing changed"); sys.exit(2)
runs = [(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_queue::tests::"],
         ["test dev_flow_queue::tests::"], [52]),
        (["cargo", "test", "-p", "aib-store", "--locked", "--lib", "flow::tests::"],
         ["test flow::tests::"], [41]),
        (["cargo", "test", "-p", "aibd", "--locked", "--test", "page_static", "the_page_is_checked_without_a_browser"],
         ["test the_page_is_checked_without_a_browser"], [1])]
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
            print(f"KNIFE DHL0 control {prefix.split()[1]}: {'GREEN' if good else 'RED'} rc={p.returncode} ran_ok={ran}")
            ok = ok and good
finally:
    for f, _ in marks:
        open(f, "w", encoding="utf-8").write(origs[f])
sys.exit(0 if ok else 1)
PY
