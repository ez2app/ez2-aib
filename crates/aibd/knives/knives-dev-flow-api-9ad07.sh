#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 1.2 (FLOW 1.2 做法 r3; 18992 r1/r2, aeb5c r1, afb95 r1): items, tickets, roles and
# the verdict, crates/aibd/src/dev_flow_api.rs, and the rules of crates/aib-store/src/flow.rs it
# answers with. Each knife breaks one protection and must turn its own test red (scripts/knife.py:
# BITES only when the named test is among the failed); the number is the test's in 做法 r3 §5.
# Run from the repo root. Picked up by the crate-knives job (job rust, the default), as
# knives-dev-flow-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }

# DFA1 (1) a sequence that is not the main database's next: the walk's events are not all written
python3 -I scripts/knife.py crates/aib-store/src/lib.rs \
   '            event.sequence = last + 1;' \
   '            event.sequence = last + 2;' \
   --expect-fail a_project_walks_claim_done_review_with_one_event_each_in_order \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DFA2 (2, R29) a key no act takes passes as another shape, not unknown_field
ka '        if e.to_string().starts_with("unknown field") {' \
   '        if false && e.to_string().starts_with("unknown field") {' \
   a_key_no_act_takes_is_unknown_field
# DFA3 (3) the same key with another body is answered, not idem_conflict
ka '        Wrote::Conflict => Err(idem_conflict()),' \
   '        Wrote::Conflict => Ok((StatusCode::OK, json!({}))),' \
   the_same_key_writes_once_and_another_body_is_idem_conflict
# DFA4 (3) the first answer is not given again
ka '        Wrote::Replayed(kept) => replayed(&kept),' \
   '        Wrote::Replayed(_kept) => Err(not_finished()),' \
   the_same_key_writes_once_and_another_body_is_idem_conflict
# DFA5 (3, aeb5c L1) the key is looked up without its caller: a seat's answer is the page's
ks '        "SELECT body_sha, answer FROM requests WHERE req_key = ?2 AND who = ?1",' \
   '        "SELECT body_sha, answer FROM requests WHERE req_key = ?2 AND ?1 = ?1",' \
   the_same_key_writes_once_and_another_body_is_idem_conflict
# DFA6 (4) the acts run with the plugin off
ka '        gate(self.on, self.opened.clone())' \
   '        gate(self.on || true, self.opened.clone())' \
   the_plugin_off_answers_plugin_off_on_every_read_and_act
# DFA7 (5, R26 one way) a seat files on an item it is not named on
ks '        if !named.contains(seat) {' \
   '        if false && !named.contains(seat) {' \
   a_seat_files_on_its_own_items_and_never_reviews_its_own_done
# DFA8 (5, R26 the other way) a seat files on none, its own items too
ks '        if !named.contains(seat) {' \
   '        if true || !named.contains(seat) {' \
   a_seat_files_on_its_own_items_and_never_reviews_its_own_done
# DFA9 (5) a seat reviews the done ticket it filed
ks '            (Some(d), ReviewOf::Done) if d.who == who => {' \
   '            (Some(d), ReviewOf::Done) if d.who == who && false => {' \
   a_seat_files_on_its_own_items_and_never_reviews_its_own_done
# DFA10 (6, afb95 L1) the seat is read from the body, not the token
ka '    file_answer(cx, Filer::Seat(seat.to_owned()), &who, body, fresh)' \
   '    file_answer(cx, Filer::Seat(body["seat_id"].as_str().unwrap_or(seat).to_owned()), &who, body, fresh)' \
   a_seat_id_in_the_body_is_not_read
# DFA11 (7) the owner's no is taken as a yes
ka '        State::Refused(_) => WindowSaid::Denied,' \
   '        State::Refused(_) => WindowSaid::Approved,' \
   the_verdict_ok_asks_the_window_and_a_no_or_a_timeout_is_no_verdict
# DFA12 (7) a window that ran out of time is taken as a yes
ka '        State::Expired => WindowSaid::Expired,' \
   '        State::Expired => WindowSaid::Approved,' \
   the_verdict_ok_asks_the_window_and_a_no_or_a_timeout_is_no_verdict
# DFA13 (8, R32) a ticket's text is put in its event
python3 -I scripts/knife.py crates/aibd/src/dev_flow.rs \
   '                "ticket_id": t.id,' \
   '                "ticket_id": t.id, "body": t.body,' \
   --expect-fail an_event_carries_no_name_and_no_ticket_text \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DFA14 (9, R26 a field taken away) the ticket's kind is no longer taken
ka '    kind: String,' \
   '    #[serde(skip)] kind: String,' \
   every_route_act_and_field_in_the_doc_exists
# DFA15 (10, M1) the 202 is kept under the key: the resend only gets the 202 again
ka '        WindowSaid::Asked(_) => KeptUnderKey::No,' \
   '        WindowSaid::Asked(_) => KeptUnderKey::Yes,' \
   the_202_is_kept_nowhere_and_the_resend_with_its_ticket_writes_once
# DFA16 (10, M1) the key's hash keeps the ticket: the send with it is another request
ka '        o.remove("ticket");' \
   '        o.remove("ticket-not");' \
   the_202_is_kept_nowhere_and_the_resend_with_its_ticket_writes_once
# DFA17 (11, R26 one way) a seat's token gives the verdict
ka '        FlowAct::Accept => WhoMay::PageOnly,' \
   '        FlowAct::Accept => WhoMay::PageAndSeat,' \
   only_the_page_plans_names_and_gives_a_verdict
# DFA18 (11, R26 the other way) a seat's token files not even its own claim
ka '        FlowAct::TicketFile => WhoMay::PageAndSeat,' \
   '        FlowAct::TicketFile => WhoMay::PageOnly,' \
   only_the_page_plans_names_and_gives_a_verdict
# DFA19 (12, L2) the 202 does not name the event the page waits for
ka '        "wait_event": crate::owner_ok::OWNER_ANSWER,' \
   '        "wait_for": crate::owner_ok::OWNER_ANSWER,' \
   the_page_waits_for_owner_answer_and_never_polls
# DFA20 (13, afb95 M1) the done ticket is not made again on the resend: the first one stays bound
ka '    let Some(done) = db.latest_done(&item.id).map_err(read_failed)? else {' \
   '    let Some(done) = db.tickets_of(&item.id).map_err(read_failed)?.into_iter().find(|t| t.kind == "done") else {' \
   a_done_filed_after_the_window_is_content_changed
# DFA21 (13, afb95 M1) the window does not bind the done ticket's hash
ka 'fn accept_params(item: &str, done_id: &str, done_sha: &str, cell: Option<&str>) -> Vec<u8> {' \
   'fn accept_params(item: &str, done_id: &str, _sha: &str, cell: Option<&str>) -> Vec<u8> { let done_sha = ""; // knife' \
   a_done_filed_after_the_window_is_content_changed
# DFA28 (13b, afb95 1.2 碼 N1) the window does not bind the done ticket's id: a done ticket with the
# same text filed after the window takes the 對
ka 'fn accept_params(item: &str, done_id: &str, done_sha: &str, cell: Option<&str>) -> Vec<u8> {' \
   'fn accept_params(item: &str, _id: &str, done_sha: &str, cell: Option<&str>) -> Vec<u8> { let done_id = ""; // knife' \
   a_done_with_the_same_text_filed_after_the_window_is_content_changed
# DFA22 (14, 18992 r2 L1) a busy window is kept under the key
ka '        WindowSaid::Unavailable(_) => KeptUnderKey::No,' \
   '        WindowSaid::Unavailable(_) => KeptUnderKey::Yes,' \
   a_busy_window_keeps_nothing_under_the_key
# DFA23 (15, afb95 L2) the names before the fixed words and the 8 characters
ka '    crate::owner_ok::fixed_then_cut(&[ACCEPT_WORDS, &done], &names, NAMES_SHOWN)' \
   '    crate::owner_ok::fixed_then_cut(&[names.as_str(), ACCEPT_WORDS, &done], "", NAMES_SHOWN)' \
   the_window_shows_the_fixed_words_and_eight_characters_before_any_name
# DFA24 (16, aeb5c L3) a seat taken off a role still counts: every row read, not each seat's last
ks '           AND r.rowid = (SELECT MAX(q.rowid) FROM item_roles q' \
   '           AND r.rowid >= (SELECT MIN(q.rowid) FROM item_roles q' \
   two_reviewers_review_and_one_taken_off_does_not
# DFA25 a stale rev is not kept under its key
ka '        FlowRefused::Stale(_) => KeptUnderKey::Yes,' \
   '        FlowRefused::Stale(_) => KeptUnderKey::No,' \
   a_stale_edit_is_kept_and_a_missing_item_is_not
# DFA26 a refusal of the moment is kept under its key
ka '        FlowRefused::ItemMissing => KeptUnderKey::No,' \
   '        FlowRefused::ItemMissing => KeptUnderKey::Yes,' \
   a_stale_edit_is_kept_and_a_missing_item_is_not
# DFA29 (7, R25) a machine with no window takes the 對 as approved: the verdict is written, not
# 403 owner_check_unavailable (1.2 完成單 r1: the no-window half had no knife)
ka '            Asked::Unavailable(why) => WindowSaid::Unavailable(why),' \
   '            Asked::Unavailable(_why) => WindowSaid::Approved,' \
   the_verdict_ok_asks_the_window_and_a_no_or_a_timeout_is_no_verdict
# DFA30 (12, R2, the never-polls half) the page reads the list again every 2 s on its own timer
python3 -I scripts/knife.py apps/web/dist/dev-flow.js \
   '  function poke() { clearTimeout(PUSH.t); PUSH.t = setTimeout(load, 250); }' \
   '  function poke() { clearTimeout(PUSH.t); PUSH.t = setInterval(load, 2000); }' \
   --expect-fail the_page_waits_for_owner_answer_and_never_polls \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DFA31 (12, R2, the never-polls half) the page asks the owner check's own route instead of waiting
# for owner.answer
python3 -I scripts/knife.py apps/web/dist/dev-flow.js \
   '  function pokeProg() { clearTimeout(PROG.t); PROG.t = setTimeout(loadProg, 250); }' \
   '  function pokeProg() { clearTimeout(PROG.t); PROG.t = setTimeout(loadProg, 250); fetch("/api/v1/owner/state"); }' \
   --expect-fail the_page_waits_for_owner_answer_and_never_polls \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DFA32 (the item read) the roles are answered each under the other's name
ka '            "roles": { "write": write, "review": review },' \
   '            "roles": { "write": review, "review": write },' \
   an_item_is_read_with_its_tickets_and_roles

# DFA27 (9, R26 a field added) the contract test stays green when an act takes one more key
python3 -I - crates/aibd/src/dev_flow_api.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "    /// Minutes the person expects it to take (1-10000).\n"
new = '    #[serde(default, rename = "note")]\n    _note: Option<String>,\n' + old
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DFA27 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, new, 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib",
                        "dev_flow_api::tests::every_route_act_and_field_in_the_doc_exists"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow_api::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran == 1
print(f"KNIFE DFA27 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY

# DFA0 the control: a change to a comment only must leave every dev_flow_api test green (R18)
python3 -I - crates/aibd/src/dev_flow_api.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The window's object (afb95 L2): aibd's fixed words and the done ticket's first 8 characters"
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DFA0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow_api::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 22
print(f"KNIFE DFA0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
