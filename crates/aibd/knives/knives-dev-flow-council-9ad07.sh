#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 乙段 2.5, 遇事不決 (做法 r3; aeb5c r1-r3, afb95 r1/r2, 18992 r1):
# crates/aibd/src/dev_flow_council.rs, the rules of crates/aib-store/src/flow.rs it answers with
# (dev-flow.sqlite version 18), its timer in crates/aibd/src/timers.rs and the page
# apps/web/dist/dev-flow-council.js. Each knife breaks one protection and must turn its own test
# red (scripts/knife.py: BITES only when the named test is among the failed); the DCN number in a
# test's comment is the test's. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_council.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_council::tests::; }
kn() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_council::tests::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/turns.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_council::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
# one test only, by its whole name: the knives of DCN-S4 have no other test to turn red
k1() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" \
         --expect-fail a_council_row_is_kept_once_by_its_trigger_and_by_its_table \
         -- cargo test -p aib-store --locked --lib \
         flow::tests::a_council_row_is_kept_once_by_its_trigger_and_by_its_table; }

# DCN1 (DCN-1, aeb5c r2) a brand nobody measured is taken
kc '    version.is_some_and(|v| table.iter().any(|r| r.brand == brand && r.version == v))' \
   '    table.is_empty() || version.is_some_and(|v| table.iter().any(|r| r.brand == brand && r.version == v))' \
   an_outside_brand_is_taken_only_when_measured
# DCN2 (DCN-2, aeb5c r3 M3) the summarizer is judged by its mode only (codex's safe seat passes)
kc '    mode == "safe" && (brand == "claude" || external_ok(table, brand, version))' \
   '    { let _ = (table, brand, version); mode == "safe" }' \
   with_an_outside_member_the_summarizer_has_no_tool
# DCN3 (DCN-2, aeb5c r2 M2) with an outside member a summarizer with tools is taken
kc '        if !no_hands(world.measured(), &sum.brand, &sum.mode, v.as_deref()) {' \
   '        if !no_hands(world.measured(), &sum.brand, &sum.mode, v.as_deref()) && sum.mode.is_empty() {' \
   with_an_outside_member_the_summarizer_has_no_tool
# DCN4 (DCN-3, afb95 r1 L2) a host or site seat sits on a council
kc '    if has_powers(&s.mode) {' \
   '    if has_powers(&s.mode) && s.brand.is_empty() {' \
   members_are_two_to_seven_with_no_powers
# DCN5 (DCN-4, R8) the author is not left out
kc '        let left_out = kind == MEMBER_SEAT && authors.contains(&member);' \
   '        let left_out = kind == MEMBER_SEAT && authors.contains(&member) && member.is_empty();' \
   the_author_is_left_out_and_never_summarizes
# DCN6 (DCN-4, aeb5c r1 L3) the author summarizes
kc '    if authors.contains(&s.summarizer) {' \
   '    if authors.contains(&s.summarizer) && s.summarizer.is_empty() {' \
   the_author_is_left_out_and_never_summarizes
# DCN7 (DCN-5, §2) per_member is not checked against the answers
kc '    if named.len() != c.per_member.len() || named != answered {' \
   '    if named.len() != c.per_member.len() || (false && named != answered) {' \
   two_answers_call_the_summarizer_and_the_person_reads_first
# DCN8 (DCN-6, R25) too few answers are summarized all the same
kc '        let k = if answered < min {' \
   '        let k = if answered < min && min == 0 {' \
   too_few_answers_stop_without_a_summary
# DCN9 (DCN-7, afb95 r1 L3) a seat that is no member answers
kc $'    if let Some(r) = member_refusal(&rows, member) {\n        return Err(r);\n    }\n    let s = settings_of(&rows).ok_or_else(not_finished)?;\n    answer_text_ok(text, s.max_words)?;' \
   $'    let s = settings_of(&rows).ok_or_else(not_finished)?;\n    answer_text_ok(text, s.max_words)?;' \
   only_a_member_answers_once_in_time_and_in_length
# DCN10 (DCN-7, afb95 r2 N1) an answer past max_words in English words is taken
kc '    if !text_ok(text, max) || !core::words_ok(text, max) {' \
   '    if !text_ok(text, max * 3) {' \
   only_a_member_answers_once_in_time_and_in_length
# DCN11 (DCN-8, 18992 r1 L2) an answer the clock marked first is taken
kc '    if marked || late || rows.mark("", CN_SUMMARIZER_CALLED).is_some() {' \
   '    if late && marked {' \
   an_answer_and_the_clock_never_both_land
# DCN12 (DCN-9, R13) the timer is kept with nothing open
kc $'    let open = cx.db.councils_open().map_err(read_failed)?;\n    let mut first: Option<i64> = None;' \
   $'    let open = cx.db.councils_open().map_err(read_failed)?;\n    let mut first: Option<i64> = Some(i64::MAX);' \
   the_timer_runs_only_while_a_council_is_open
# DCN13 (DCN-10, aeb5c r3 L4) an outside member never sent has no send deadline
kc '    (m.kind == MEMBER_EXTERNAL).then(|| rows.council.opened_ms.saturating_add(wait_ms))' \
   '    (m.kind == MEMBER_EXTERNAL && wait_ms < 0).then(|| rows.council.opened_ms.saturating_add(wait_ms))' \
   an_outside_member_never_sent_is_not_sent
# DCN14 (DCN-10, aeb5c r3 L4) not_sent counts as an answer
kc '        let answered = rows.answers.len();' \
   '        let answered = rows.answers.len() + rows.marks.iter().chain(w.marks.iter()).filter(|m| m.kind == CN_NOT_SENT).count();' \
   an_outside_member_never_sent_is_not_sent
# DCN15 (DCN-11, aeb5c r2 L2) the outside clock starts at the opening
kc '        return rows.send(member).map(|s| s.at_ms.saturating_add(wait_ms));' \
   '        return Some(rows.council.opened_ms.saturating_add(wait_ms));' \
   the_outside_clock_starts_at_the_send_and_the_summary_has_a_deadline
# DCN16 (DCN-11, aeb5c r1 L1) the summary has no deadline
kc '    let past = summary_due(rows, wait).is_some_and(|d| now >= d);' \
   '    let past = summary_due(rows, wait).is_some_and(|d| now >= d && d < 0);' \
   the_outside_clock_starts_at_the_send_and_the_summary_has_a_deadline
# DCN17 (DCN-11, R25) a conclusion after summarizer_failed is taken
kc $'    if rows.ended() {\n        return Err("council_ended");\n    }\n    let Some(due) = summary_due(rows, s.wait_ms()) else {' \
   $'    let Some(due) = summary_due(rows, s.wait_ms()) else {' \
   the_outside_clock_starts_at_the_send_and_the_summary_has_a_deadline
# DCN18 (DCN-12, afb95 r1 L3) a left-out author reads its council
kc '        Some(m) if m.excluded.is_some() => Some(Refused::new(' \
   '        Some(m) if m.excluded.is_some() && m.kind.is_empty() => Some(Refused::new(' \
   who_reads_a_council
# DCN19 (DCN-12, afb95 r1 L3) a member reads the other answers
kc $'        "role": "member",\n        "question": question,' \
   $'        "role": "member",\n        "answers": rows.answers.iter().map(|a| a.text.clone()).collect::<Vec<_>>(),\n        "question": question,' \
   who_reads_a_council
# DCN20 (DCN-13, afb95 r1 L4) the previous cell's result goes without being ticked
kc '    for g in all.iter().filter(|g| picked.contains(&g.id)) {' \
   '    for g in all.iter().filter(|g| picked.contains(&g.id) || g.kind == "prev") {' \
   the_outside_text_is_the_question_and_the_ticked_paragraphs_masked
# DCN21 (DCN-13, §3) this machine's words are not masked
kc '            l = l.replace(w.as_str(), MASKED);' \
   '            l = l.replace(w.as_str(), w.as_str());' \
   the_outside_text_is_the_question_and_the_ticked_paragraphs_masked
# DCN22 (DCN-13, §3) an IPv4 address is not masked
kc '            l = l.replace(&a, MASKED);' \
   '            l = l.replace(&a, &a);' \
   the_outside_text_is_the_question_and_the_ticked_paragraphs_masked
# DCN23 (DCN-14, afb95 r1 L1) the send does not scan again
kc '    if !built.hits.is_empty() {' \
   '    if !built.hits.is_empty() && built.chars < 0 {' \
   the_send_goes_only_through_the_window_with_the_text_shown
# DCN24 (DCN-14, afb95 r1 M1) the SHA-256 shown is not compared
kc '    if built.sha256 != b.text_sha256 {' \
   '    if built.sha256 != b.text_sha256 && b.text_sha256.is_empty() {' \
   the_send_goes_only_through_the_window_with_the_text_shown
# DCN25 (DCN-14, R24 R25) the window's no sends all the same
kc '    if said != WindowSaid::Approved {' \
   '    if said != WindowSaid::Approved && said != WindowSaid::Denied {' \
   the_send_goes_only_through_the_window_with_the_text_shown
# DCN26 (DCN-15, 第 14 節) the usage limit does not hold the send
kc '    if usage_at_limit(used, p.and_then(|p| p.budget_milli)) {' \
   '    if usage_at_limit(used, p.and_then(|p| p.budget_milli)) && used < 0 {' \
   at_the_usage_limit_nothing_is_sent
# DCN27 (DCN-16, 18992 r1 N1) a stop's outside folder stays
kc '        remove_dir(&e.path());' \
   '        let _ = e.path();' \
   outside_folders_a_stop_left_are_removed_at_start
# DCN28 (DCN-17, §1) a combo name is kept twice
kc '    if !cx.db.add_council_combo(row).map_err(read_failed)? {' \
   '    if !cx.db.add_council_combo(row).map_err(read_failed)? && id.is_empty() {' \
   a_combo_name_is_kept_once
# DCN29 (DCN-18, §2) a line of the conclusion past 300 characters is taken
kc '        .any(|p| !text_ok(&p.said, core::SAID_MAX))' \
   '        .any(|p| !text_ok(&p.said, core::SAID_MAX * 2))' \
   a_reply_without_its_json_block_is_a_failed_summary
# DCN30 (DCN-19, R32) the page answers for a seat
kc '        CouncilAct::Answer => WhoMay::SeatOnly,' \
   '        CouncilAct::Answer => WhoMay::PageOnly,' \
   each_act_is_the_page_s_or_a_seat_s
# DCN31 (DCN-20, R2 R15) the page reads on a timer
python3 -I scripts/knife.py apps/web/dist/dev-flow-council.js \
   "  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   "  setInterval(load, 5000); document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   --expect-fail the_page_reads_on_events_and_sends_through_the_window \
   -- cargo test -p aibd --locked --lib dev_flow_council::tests::
# DCN32 (DCN-20, afb95 r1 M1) the page sends with a scan hit
python3 -I scripts/knife.py apps/web/dist/dev-flow-council.js \
   "b.disabled = S.acting || hits.length > 0 || !!S.wait || !P.got.text_sha256;" \
   "b.disabled = S.acting || !!S.wait;" \
   --expect-fail the_page_reads_on_events_and_sends_through_the_window \
   -- cargo test -p aibd --locked --lib dev_flow_council::tests::

# DCN33 (DCN-S1) a version 16 file is not brought to the council version
ks '    if from < V_COUNCIL {' \
   '    if from < V_COUNCIL && from < 0 {' \
   a_version_16_file_comes_to_the_council_version_with_every_table
# DCN34 (DCN-S4, 18992 r1 L2) a member answers twice: the table's own UNIQUE, asked with the trigger
# away (with it there the trigger answers first and this knife could not bite)
k1 $'    words   INTEGER NOT NULL,\n    at_ms   INTEGER NOT NULL,\n    at      TEXT NOT NULL,\n    UNIQUE (council, member)\n' \
   $'    words   INTEGER NOT NULL,\n    at_ms   INTEGER NOT NULL,\n    at      TEXT NOT NULL\n'
# DCN35 (DCN-S4) a mark of a kind is written twice: the same of council_marks
k1 $'    at      TEXT NOT NULL,\n    UNIQUE (council, member, kind)\n' \
   $'    at      TEXT NOT NULL\n'
# DCN36 (DCN-S3, R13) an ended council is still open
ks "            \"WHERE id NOT IN (SELECT council FROM council_marks WHERE member = '' AND kind IN \\" \
   "            \"WHERE id NOT IN (SELECT council FROM council_marks WHERE member = 'x' AND kind IN \\" \
   a_council_is_open_until_it_ends_and_a_combo_name_is_kept_once

# DCN37 (R2, R13, ADR 0005) the council timer is not registered
python3 -I scripts/knife.py crates/aibd/src/timers.rs \
   $'    &DEV_FLOW_CLEAN_DUE,\n    &DEV_FLOW_COUNCIL_WAIT,\n' \
   $'    &DEV_FLOW_CLEAN_DUE,\n' \
   --expect-fail timers_every_declared_timer_is_registered \
   -- cargo test -p aibd --locked --lib timers::tests::

# DCN38 (DCN-21, afb95 2.5 L1) two sends at one time: whether it went is not read again
kc $'    if now.send(&m.member).is_some() {\n        return Err(refused_code("already_sent"));' \
   $'    if now.send(&m.member).is_some() && now.members.is_empty() {\n        return Err(refused_code("already_sent"));' \
   two_sends_at_one_time_open_once
# DCN39 (DCN-21, afb95 2.5 L1) two sends at one time are not held apart
kc $'    let _one = sending()\n        .lock()\n        .unwrap_or_else(std::sync::PoisonError::into_inner);' \
   $'    drop(\n        sending()\n            .lock()\n            .unwrap_or_else(std::sync::PoisonError::into_inner),\n    );' \
   two_sends_at_one_time_open_once

# DCN40 (DCN-22, 18992 2.5 M1) any turn of the seat is taken for its answer
kc '        began: false,' \
   '        began: true,' \
   only_the_turn_of_the_note_is_the_answer
# DCN41 (DCN-22, 18992 2.5 M1) a note written does not begin the answer's turn
kc '        h.began = true;' \
   '        h.began = h.seat.is_empty();' \
   only_the_turn_of_the_note_is_the_answer
# DCN42 (DCN-23, 18992 2.5 L1) a council out of time drops the wait of the others on its seat
kc '    g.remove(&call_key(council, seat, part));' \
   '    g.retain(|k, h| h.seat != seat && *k != call_key(council, seat, part));' \
   two_councils_on_one_seat_do_not_mix
# DCN43 (DCN-25, 18992 2.5 M1) a queued note is written into a turn under way
kn '        let k = flow_key.filter(|_| alone).map(str::to_owned);' \
   '        let k = flow_key.filter(|_| alone && line.is_empty()).map(str::to_owned);' \
   a_councils_note_is_written_alone_and_between_turns
# DCN45 (DCN-26, afb95 int8 L1) the wait is said to begin only after the write: the answer is
# missed and the next turn taken for it
kt '        begun();' \
   '        let _ = begun;' \
   a_turn_over_before_the_write_returns_is_the_answer
# DCN46 (DCN-27, afb95 int8 L1) a note is written into the turn a person's text began
kt '            if g.contains_key(seat) {' \
   '            if g.contains_key(seat) && at.is_empty() {' \
   a_persons_text_that_came_first_is_not_the_answer
# DCN47 (DCN-28, afb95 int8 L1) a note not written in time is still taken to have begun
kc '        h.began = false;' \
   '        h.began = h.began || h.said.is_empty();' \
   a_note_not_written_in_time_is_not_answered_yet
# DCN44 (DCN-24, 18992 L2) a kick while the thread ends is lost
kc $'    if n != *seen {\n        *seen = n;\n        return false;' \
   $'    if n != *seen {\n        *seen = n;\n    }\n    if n != *seen {\n        return false;' \
   a_kick_while_the_thread_ends_is_not_lost
# DCN48 (DCN-S4) a member is in a council twice: the UNIQUE of council_members
k1 $'    excluded TEXT,\n    at       TEXT NOT NULL,\n    UNIQUE (council, member)\n' \
   $'    excluded TEXT,\n    at       TEXT NOT NULL\n'
# DCN49 (DCN-S4) a council has two conclusions: the UNIQUE of council_conclusions
k1 $'    id        TEXT PRIMARY KEY,\n    council   TEXT NOT NULL UNIQUE,\n' \
   $'    id        TEXT PRIMARY KEY,\n    council   TEXT NOT NULL,\n'
# DCN50 (DCN-S4) the trigger of council_members looks at the id only (the table's name is in the anchor:
# two tables have the same key words)
k1 $'        table: "council_members",\n        cols: CN_MEMBER_COLS,\n        key: "id = NEW.id OR (council = NEW.council AND member = NEW.member)",\n' \
   $'        table: "council_members",\n        cols: CN_MEMBER_COLS,\n        key: "id = NEW.id",\n'
# DCN51 (DCN-S4) the trigger of council_answers looks at the id only (the table's name is in the anchor:
# two tables have the same key words)
k1 $'        table: "council_answers",\n        cols: CN_ANSWER_COLS,\n        key: "id = NEW.id OR (council = NEW.council AND member = NEW.member)",\n' \
   $'        table: "council_answers",\n        cols: CN_ANSWER_COLS,\n        key: "id = NEW.id",\n'
# DCN52 (DCN-S4) the trigger of council_marks looks at the id only (the table's name is in the anchor:
# two tables have the same key words)
k1 $'        table: "council_marks",\n        cols: CN_MARK_COLS,\n        key: "id = NEW.id OR (council = NEW.council AND member = NEW.member AND kind = NEW.kind)",\n' \
   $'        table: "council_marks",\n        cols: CN_MARK_COLS,\n        key: "id = NEW.id",\n'
# DCN53 (DCN-S4) the trigger of council_conclusions looks at the id only (the table's name is in the anchor:
# two tables have the same key words)
k1 $'        table: "council_conclusions",\n        cols: CN_CONCLUSION_COLS,\n        key: "id = NEW.id OR council = NEW.council",\n' \
   $'        table: "council_conclusions",\n        cols: CN_CONCLUSION_COLS,\n        key: "id = NEW.id",\n'

# DCN54 (DCN-S4) the same text goes to an outside member twice: the UNIQUE of council_sends
k1 $'    ticket      TEXT NOT NULL,\n    by          TEXT NOT NULL,\n    at_ms       INTEGER NOT NULL,\n    at          TEXT NOT NULL,\n    UNIQUE (council, member)\n' \
   $'    ticket      TEXT NOT NULL,\n    by          TEXT NOT NULL,\n    at_ms       INTEGER NOT NULL,\n    at          TEXT NOT NULL\n'
# DCN55 (DCN-S4) two combos have the same name: the UNIQUE of council_combos
k1 $'    name_key     TEXT NOT NULL UNIQUE,\n    members_json TEXT NOT NULL,\n' \
   $'    name_key     TEXT NOT NULL,\n    members_json TEXT NOT NULL,\n'
# DCN56 (DCN-S4) the trigger of council_sends looks at the id only
k1 $'        table: "council_sends",\n        cols: CN_SEND_COLS,\n        key: "id = NEW.id OR (council = NEW.council AND member = NEW.member)",\n' \
   $'        table: "council_sends",\n        cols: CN_SEND_COLS,\n        key: "id = NEW.id",\n'
# DCN57 (DCN-S4) the trigger of council_combos looks at the id only
k1 $'        table: "council_combos",\n        cols: CN_COMBO_COLS,\n        key: "id = NEW.id OR name_key = NEW.name_key",\n' \
   $'        table: "council_combos",\n        cols: CN_COMBO_COLS,\n        key: "id = NEW.id",\n'

# DCN0 the control: a change to a comment only must leave every council test green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DCN0 \
  --mark crates/aibd/src/dev_flow_council.rs '/// Who reads a council.' \
  --run 'test dev_flow_council::tests::=18' \
  -- cargo test -p aibd --locked --lib dev_flow_council::tests::
