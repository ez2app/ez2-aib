#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.2.1 / 3.2.2, progress and coming back after a stop (FLOW 甲段其餘 做法 r2 §B; 18992 r1
# 核過 with L2, L3): crates/aibd/src/dev_flow_resume.rs (progress, the waits after a stop, the
# call-back mark), the flow's own voice in crates/aibd/src/seat_send.rs (system:flow), the item's
# answer in crates/aibd/src/dev_flow_api.rs and the page's progress in apps/web/dist/dev-flow.js.
# Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo
# root. Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-hand-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_resume.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_resume::tests::; }
kn() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib flow_; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ks() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib seats::tests::a_work_seat_is_read_denied; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# DFR1 the note to a seat back at its task goes as system:next (the seat's own next step), not the flow's voice
kn 'pub const FLOW_FROM: &str = "system:flow";' \
   'pub const FLOW_FROM: &str = "system:next";' \
   a_stop_on_purpose_joins_the_time_and_the_seat_back_gets_the_flows_note
# DFR2 the flow's voice writes its row from the next-step sender
kn '            Voice::Flow => FLOW_FROM,' \
   '            Voice::Flow => NEXT_FROM,' \
   a_flow_note_is_the_flows_own_voice
# DFR3 after a crash the flow reaches the seat by itself, as if revive had brought it back
kr '            if back.contains(&w.seat) {' \
   '            if true || back.contains(&w.seat) {' \
   a_crash_marks_the_task_to_be_called_back_and_opens_no_seat
# DFR4 a crash is not marked 中斷,等你叫回 (the mark kept under the seat, not the wait)
kr '                    calls.insert(w.wait.clone(), w.seat.clone());' \
   '                    calls.insert(w.seat.clone(), w.seat.clone());' \
   a_crash_marks_the_task_to_be_called_back_and_opens_no_seat
# DFR5 another seat's restart lifts the mark (and gets the note)
kr '            .filter(|(_, s)| s.as_str() == seat)' \
   '            .filter(|(_, s)| !s.is_empty() || s.as_str() == seat)' \
   a_crash_marks_the_task_to_be_called_back_and_opens_no_seat
# DFR6 the note leaves out the cell the task broke in
kr '        Some(t) => format!("你在 {item} 任務的 {cell} 格,上一張單子是 {t}"),' \
   '        Some(t) => format!("你在 {item} 任務,上一張單子是 {t}"),' \
   a_stop_on_purpose_joins_the_time_and_the_seat_back_gets_the_flows_note
# DFR7 the progress names the cell the task left, not the one it moved to
kr '            .map(|s| s.to_cell.clone())' \
   '            .map(|s| s.from_cell.clone())' \
   a_step_move_changes_the_cell_and_the_time_together
# DFR8 a cell's time is not counted
kr '            None => out.cells.push((s.cell.clone(), ms)),' \
   '            None => out.cells.push((s.cell.clone(), 0)),' \
   a_step_move_changes_the_cell_and_the_time_together
# DFR9 the item's answer carries no progress
ka '            "progress": progress.json(),' \
   '            "progress": json!({ "ms": progress.ms }),' \
   an_item_is_read_with_its_tickets_and_roles
# DFR10 a work seat opened before the plugin's file was made reads it (afb95 e280cb0c9 L1)
ks '    "dev-flow.sqlite",' \
   '    "dev-flow.sqlite.x",' \
   a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# DFR11 the file's write-ahead log is left readable (afb95 e280cb0c9 L1)
ks '    "dev-flow.sqlite-wal",' \
   '    "dev-flow.sqlite-wal.x",' \
   a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# DFR12 a note goes in the system's voice with ids of any shape (afb95 e280cb0c9 L2)
kr '    if !note_shape_ok(&w.item, &w.cell, w.ticket.as_deref()) {' \
   '    if false && !note_shape_ok(&w.item, &w.cell, w.ticket.as_deref()) {' \
   a_note_goes_only_with_ids_of_its_shape
# DFR13 a cell of any characters passes the shape (afb95 e280cb0c9 L2)
kr "            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')" \
   "            .all(|_| true)" \
   a_note_goes_only_with_ids_of_its_shape

# DFRP1 a hidden tab draws the progress
kp "    if (document.hidden || sig === PROG.drawn) return; // 藏起來不畫;一樣不動" \
   "    if (sig === PROG.drawn) return; // 藏起來不畫;一樣不動"
# DFRP2 a hidden tab reads the progress
kp "    if (document.hidden || !openId) return; // 藏起來不讀不畫:回到前景那一下會讀" \
   "    if (!openId) return; // 藏起來不讀不畫:回到前景那一下會讀"
# DFRP3 the same progress read again is drawn again
kp "    if (document.hidden || sig === PROG.drawn) return; // 藏起來不畫;一樣不動" \
   "    if (document.hidden) return; // 藏起來不畫;一樣不動"
# DFRP4 another project's step move reads this one's progress again
kp "blk.includes('\"type\":\"' + t + '\"') && blk.includes('\"project_id\":\"' + openId + '\"')" \
   "blk.includes('\"type\":\"' + t + '\"')"

# DFR14 (afb95 e280cb0c9 L1; 甲段其餘 完成單 r1: -shm had no knife) the file's shared-memory index
# is left readable
ks '    "dev-flow.sqlite-shm",' \
   '    "dev-flow.sqlite-shm.x",' \
   a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# DFR15 (§B 2) any wait is taken as one after a stop: a task waiting in review is waited back for
kr '        if !after_interruption(&db.spans_of(&open.run)?, &open) {' \
   '        if false && !after_interruption(&db.spans_of(&open.run)?, &open) {' \
   only_a_wait_after_an_interruption_is_a_wait_to_come_back

# DFR0 the control: a change to a comment only must leave every test these knives use green (R18)
python3 -I - crates/aibd/src/dev_flow_resume.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The note a seat back at its task gets: ids and the cell's code only (R32)."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DFR0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "flow_"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow_resume::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 5
print(f"KNIFE DFR0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
