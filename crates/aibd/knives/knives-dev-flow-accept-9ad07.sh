#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 6.1, 驗收、不對就退回 (FLOW 甲段其餘 做法 r2 §E; 18992 r1 核過): 不對 (dev_flow_accept
# verdict not_ok) names at least one line of 怎麼試 in force and what the person saw, else it is
# refused; it is written with its item_sendbacks row (crates/aib-store/src/flow.rs), its event
# carries ids and line numbers only (crates/aibd/src/dev_flow.rs), the step machine moves the task
# back to code from its review step with the lines in its words (crates/aibd/src/dev_flow_steps.rs),
# and the latest writer, when it is there, gets one note in the
# flow's own voice without the person's words (crates/aibd/src/dev_flow_api.rs). The page lights
# 對 only with every line ticked, sends 不對 only with a line and what was seen, and resends 對
# only with an approved window's ticket under the same key (apps/web/dist/dev-flow.js).
# Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo
# root. Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-team-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kf() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kk() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_desk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kst() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# FE1 不對 with no line is taken
ka '    if lines.is_empty() || lines.len() > LINES_MAX || lines[0] < 1 || !named_once {' \
   '    if lines.len() > LINES_MAX || lines.first().is_some_and(|n| *n < 1) || !named_once {' \
   a_not_ok_without_a_line_or_what_was_seen_is_refused
# FE2 不對 with nothing seen is taken
ka '    if !saw_ok(&saw) {' \
   '    if !saw_ok(&saw) && false {' \
   a_not_ok_without_a_line_or_what_was_seen_is_refused
# FE3 對 may carry lines and what was seen
ka '            if b.lines.is_some() || b.saw.is_some() {' \
   '            if b.lines.is_some() && b.saw.is_some() {' \
   a_not_ok_without_a_line_or_what_was_seen_is_refused
# FE4 a writer not there (archived) counts as there and is told (R25)
ka '            let here = s.state != aib_store::ARCHIVED;' \
   '            let here = s.state != aib_store::ARCHIVED || true;' \
   a_writer_not_there_is_not_told_and_the_page_waits
# FE5 the task is not moved back to code (寫程式)
ka '            Some(steps) => moved_back(steps, item, &who, &from),' \
   '            Some(steps) => item.is_empty().then(|| moved_back(steps, item, &who, &from)).flatten(),' \
   a_not_ok_goes_back_to_the_latest_writer_with_its_lines_in_the_flows_voice
# FE6 the writer's letter does not say which line was sent back
kk '                return Ok(Some((t.id.clone(), b.lines.clone())));' \
   '                return Ok(Some((t.id.clone(), Vec::new())));' \
   a_not_ok_goes_back_to_the_latest_writer_with_its_lines_in_the_flows_voice
# FE7 the writer is the first seat named, not the latest
kf '         ORDER BY r.rowid DESC LIMIT 1",' \
   '         ORDER BY r.rowid LIMIT 1",' \
   a_not_ok_goes_back_to_the_latest_writer_with_its_lines_in_the_flows_voice
# FE8 a line not in force is taken
kf '            if let Some(n) = missing {' \
   '            if let Some(n) = missing.filter(|_| false) {' \
   a_not_ok_without_a_line_or_what_was_seen_is_refused
# FE9 the sent-back event carries what the person saw (R32)
kd '                "ticket_id": b.id,' \
   '                "ticket_id": format!("{} {}", b.id, b.saw),' \
   an_event_carries_no_name_and_no_ticket_text
# FE10 the step back's words leave out the person's 不對: no line, no verdict id (3.1's prompt_of)
ks '        let person = self.db.last_sendback(item)?.map(|b| Back {' \
   '        let person = self.db.last_sendback(item)?.filter(|_| false).map(|b| Back {' \
   a_not_ok_goes_back_to_the_latest_writer_with_its_lines_in_the_flows_voice
# FE15 (18992 31t r1 L1) a 不對 letter a kill lost is not sent again at the next start: the writer is
# never told, and the page would say 已退回給 it
ks $'        self.walk_all_pending();\n        self.desk.everyone();' \
   '        self.walk_all_pending();' \
   a_not_ok_note_lost_to_a_kill_is_sent_at_the_next_start_once
# FE16 (L1) a letter that went is not marked: the page says for good that it reached nobody
kk '                    self.db.call_sent(&row.id, &at)?;' \
   '                    let _ = &at;' \
   a_not_ok_note_lost_to_a_kill_is_sent_at_the_next_start_once
# FE17 (L2) after the person's act no seat is looked at: the writer named after an archived one
# does not get the 不對 that reached nobody
kk '        if changes && (status == StatusCode::OK || status == StatusCode::CONFLICT) {' \
   '        if changes && seat.is_some() && status != StatusCode::ACCEPTED {' \
   a_not_ok_to_an_archived_writer_reaches_the_writer_named_after
# FE17b (甲段其餘 §E) the writer named before the latest is called too
kn '        let passed_on = self.db.writer(id)?.is_some_and(|w| w != seat);' \
   '        let passed_on = self.db.writer(id)?.is_some_and(|w| w != seat && w.is_empty());' \
   a_not_ok_goes_back_to_the_latest_writer_with_its_lines_in_the_flows_voice
# FE18 (L2) an archived writer is not said to be archived: the page waits for it for good
ks '    matches!(store.seat(seat), Ok(Some(s)) if s.state == aib_store::ARCHIVED)' \
   '    matches!(store.seat(seat), Ok(Some(s)) if s.state == aib_store::ARCHIVED && false)' \
   a_not_ok_to_an_archived_writer_reaches_the_writer_named_after
# FE19 (18992 31t r1 N3) 對 on a done the person sent back asks the window and is written
ka '        if back.is_some_and(|b| b.done_ticket == done.id) {' \
   '        if back.is_some_and(|b| b.done_ticket == done.id) && false {' \
   an_ok_after_a_not_ok_on_the_same_done_is_refused
# FE21 (afb95 31t) a 你審 cell's 對 on a done sent back is asked its gate first (not_waiting_on_this)
ka '    if failed.is_none() {' \
   '    if failed.is_none() && minor_accept {' \
   a_person_cells_ok_after_its_not_ok_on_the_same_done_is_refused

# The store's own test of the 不對 row (§E 2; 甲段其餘 完成單 r1: it had no knife of its own),
# crates/aib-store/src/flow.rs run against aib-store's flow tests
# FE11 a 不對 on a done ticket that is no longer the latest is written (DoneChanged gone; 18992
# 31t r1 L6: one literal line, found once, through kst so knife-anchors reads it)
kst '            let back_on_an_older_done = latest != done_id;' \
   '            let back_on_an_older_done = latest != done_id && false;' \
   a_send_back_is_kept_with_its_verdict_and_a_version_4_file_gets_the_table
# FE12 a line not in force is written with the 不對 (the store's half of FE8)
kst '            if let Some(n) = missing {' \
   '            if let Some(n) = missing.filter(|_| false) {' \
   a_send_back_is_kept_with_its_verdict_and_a_version_4_file_gets_the_table
# FE13 (R14) item_sendbacks rows can be changed and deleted: no append-only triggers on them
kst '        since: 5,' \
   '        since: 99,' \
   a_send_back_is_kept_with_its_verdict_and_a_version_4_file_gets_the_table
# FE14 the writer is the first seat named, not the latest in force (the store's half of FE7)
kst '         ORDER BY r.rowid DESC LIMIT 1",' \
   '         ORDER BY r.rowid LIMIT 1",' \
   a_send_back_is_kept_with_its_verdict_and_a_version_4_file_gets_the_table
# FE20 (18992 31t r1 N3, the store's half of FE19) the verdict's transaction writes 對 on a done
# sent back
kst '            if done_sent_back_in(&tx, &done_id)? {' \
   '            if done_sent_back_in(&tx, &done_id)? && false {' \
   a_send_back_is_kept_with_its_verdict_and_a_version_4_file_gets_the_table

# FEP1 對 is lit with a line not ticked
kp "    ok.disabled = left.length > 0 || ACC.busy;" \
   "    ok.disabled = ACC.busy;"
# FEP2 不對 is sent with no line
kp "    if (!lines.length) return accSay(W.a_need_line);" \
   "    if (false) return accSay(W.a_need_line);"
# FEP3 不對 is sent with nothing seen
kp "    if (!saw || [...saw].length > 2000) return accSay(W.a_need_saw);" \
   "    if ([...saw].length > 2000) return accSay(W.a_need_saw);"
# FEP4 a refused window is sent again with its ticket
kp "        if (said !== 'approved') { ACC.okKey = ''; return accSay(said === 'no_stream' ? W.a_stream : W.a_denied); }" \
   "        if (said === 'no_stream') { ACC.okKey = ''; return accSay(W.a_stream); }"
# FEP5 the resend with the ticket goes under another key
kp "      r = await call('POST', '/api/v1/act', Object.assign({}, body, { ticket: r.body.ticket }));" \
   "      r = await call('POST', '/api/v1/act', Object.assign({}, body, { ticket: r.body.ticket, idem_key: newKey() }));"
# FEP6 (18992 31t r1 L2) an archived writer is waited for (等 … 回來), not changed for another
kp "    if (b.writer_archived === true) return fill(W.a_back_gone, { who });" \
   "    if (false) return fill(W.a_back_gone, { who });"
# FEP7 (L1) the page says 已退回給 before the note reached the writer
kp "    return b.told ? fill(W.a_back_sending, { who }) : fill(W.a_back_wait, { who });" \
   "    return b.told ? fill(W.a_back_told, { who, list }) : fill(W.a_back_wait, { who });"
# FEP8 (N3) 對 is lit on a done sent back
kp "    if (sb && typeof sb === 'object' && sb.open) ok.disabled = true; // 這張已按過不對(18992 31t r1 N3):等新的完成單" \
   "    if (false) ok.disabled = true;"

# FE0 the control: a change to a comment only must leave every test these knives use green (R18):
# dev_flow_api's and, for FE11-FE14, aib-store's flow tests
python3 -I - crates/aibd/src/dev_flow_api.rs crates/aib-store/src/flow.rs <<'PY'
import subprocess, sys
api, store = sys.argv[1], sys.argv[2]
marks = [(api, "/// The note a 不對 gives its writer in the flow's own voice, when the writer was there: ids and"),
         (store, "/// One 「不對」 by its verdict ticket's id.")]
origs = {}
for f, old in marks:
    origs[f] = open(f, encoding="utf-8").read()
    if origs[f].count(old) != 1:
        print("KNIFE FE0 control: pattern not found once; nothing changed"); sys.exit(2)
runs = [(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::"],
         "test dev_flow_api::tests::", 36),
        (["cargo", "test", "-p", "aib-store", "--locked", "--lib", "flow::tests::"],
         "test flow::tests::", 35)]
ok = True
try:
    for f, old in marks:
        open(f, "w", encoding="utf-8").write(origs[f].replace(old, old + " (control)", 1))
    for cmd, prefix, least in runs:
        p = subprocess.run(cmd, capture_output=True, text=True)
        out = p.stdout + p.stderr
        ran = sum(1 for ln in out.splitlines() if ln.startswith(prefix) and ln.rstrip().endswith("ok"))
        good = p.returncode == 0 and ran >= least
        print(f"KNIFE FE0 control {cmd[3]}: {'GREEN' if good else 'RED'} rc={p.returncode} ran_ok={ran}")
        ok = ok and good
finally:
    for f, _ in marks:
        open(f, "w", encoding="utf-8").write(origs[f])
sys.exit(0 if ok else 1)
PY
