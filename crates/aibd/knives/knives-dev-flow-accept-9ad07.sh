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
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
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
ka '            Some(steps) => moved_back(steps, &step),' \
   '            Some(steps) => { let _ = (steps, &step); }' \
   a_not_ok_goes_back_to_the_latest_writer_with_its_lines_in_the_flows_voice
# FE6 the person's words go into the system's voice (R32)
ka '        text: format!("{head},怎麼試第 {lines} 條沒過,退回單 {id}"),' \
   '        text: format!("{head},怎麼試第 {lines} 條沒過,退回單 {id} {}", b.saw),' \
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

# FE0 the control: a change to a comment only must leave every test these knives use green (R18)
python3 -I - crates/aibd/src/dev_flow_api.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The note a 不對 gives its writer in the flow's own voice, when the writer was there: ids and"
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FE0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow_api::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 33
print(f"KNIFE FE0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
