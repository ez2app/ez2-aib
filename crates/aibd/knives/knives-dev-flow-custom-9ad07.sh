#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.4, 自己創造格子 (做法 r4; afb95 r1/r3/r4, aeb5c r1/r3, 18992 r1):
# crates/aibd/src/dev_flow_custom.rs (the cells, the 問你 before one, the gate on a seat's tools),
# where it is called (seat_input.rs, dev_flow_api.rs, dev_flow_steps.rs) and the rules of
# crates/aib-store/src/flow.rs and flow/custom.rs it answers with (dev-flow.sqlite version 19).
# Each knife breaks one protection and must turn its own test red (scripts/knife.py: BITES only
# when the named test is among the failed); the DCU number in a test's comment is the test's.
# Run from the repo root.
# Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_custom.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_custom::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
ku() { python3 -I scripts/knife.py crates/aib-store/src/flow/custom.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::custom::tests::; }

# DCU1 (DCU-1, §1, 2.2 N2) a built-in cell's name is taken by the person's cell
kc '    if builtin_names().contains(&key) {' \
   '    if builtin_names().contains(&key) && key.is_empty() {' \
   a_cells_body_is_checked_and_built_in_names_are_taken
# DCU2 (DCU-2, aeb5c r1 L1) a cell that declares gets no 問你 before it
kc '        if c.kind == KIND_CUSTOM && !guarded && needs_guard(&c, classes)? {' \
   '        if c.kind == KIND_CUSTOM && !guarded && needs_guard(&c, classes)? && c.key.is_empty() {' \
   guard_cells_puts_one_ask_right_before_and_clears_orphans
# DCU3 (DCU-2, 做法 r4 §3 test 10) a 問你 that guards nothing any more stays
kc '        if fits {' \
   '        if fits || c.kind == KIND_ASK {' \
   guard_cells_puts_one_ask_right_before_and_clears_orphans
# DCU4 (DCU-3, aeb5c r1 L2) site_push is a tool with no class
kc '    (crate::site_seat::PUSH, ToolKind::Classed(PUSH_OUT)),' \
   '    (crate::site_seat::PUSH, READS),' \
   every_tool_and_seat_act_has_its_class
# DCU5 (DCU-4, §3 test 1) a class the cell does not declare goes through
kc '    if !classes.iter().all(|c| declared.contains(c)) {' \
   '    if !classes.iter().all(|c| declared.contains(c)) && classes.is_empty() {' \
   a_tool_its_cell_does_not_declare_is_refused_and_kept
# DCU6 (DCU-5, aeb5c r1 M1) the cell's tools work with no yes
kc '    if !answered {' \
   '    if !answered && version < 0 {' \
   push_needs_the_yes_and_the_table
# DCU7 (DCU-6, R33) the table can let host through
kc '            ActionClass::Host => false,' \
   '            ActionClass::Host => self.push,' \
   host_is_never_let_through
# DCU8 (DCU-17, 18992 r1 N2) host_exec is judged by the cell, not refused first
kc '    if classes.contains(&ActionClass::Host) {' \
   '    if classes.contains(&ActionClass::Host) && tasks.is_empty() {' \
   a_seat_with_powers_is_not_given_the_cell
# DCU9 (DCU-7, afb95 r3) a built-in cell is not refused as declaring nothing
kc '    if cells[i].kind != KIND_CUSTOM {' \
   '    if cells[i].kind == "no_such_kind" {' \
   a_built_in_cell_lets_no_classed_tool_through
# DCU10 (DCU-9, aeb5c r1 M1) a yes holds for every later entry
kc '    let before = at.and_then(|n| n.checked_sub(1)).and_then(|n| steps.get(n));' \
   '    let before = steps.iter().find(|s| s.to_cell == step.from_cell && at.is_some());' \
   a_yes_holds_for_the_next_entry_only
# DCU11 (DCU-10, aeb5c r3 N1) the latest version is read, not the step's
kc '        .custom_version(&id, version)?' \
   '        .custom_version(&id, version + 1)?' \
   the_yes_and_the_step_are_one_version
# DCU12 (DCU-10, aeb5c r1 M2) a yes on another version counts
kc '            .filter(|a| a.cell == id && a.version == version),' \
   '            .filter(|a| a.cell == id),' \
   the_yes_and_the_step_are_one_version
# DCU13 (DCU-11, afb95 r3 L5) a reviewer uses the cell's classes
kc '    if worker.seat.as_deref() != Some(seat) {' \
   '    if worker.seat.is_none() {' \
   only_the_steps_seat_on_one_task_uses_the_cells_classes
# DCU14 (DCU-11, aeb5c r3 L4) a seat on two open tasks is judged by the first
kc '            [one] => Ok(one),' \
   '            [one, ..] => Ok(one),' \
   only_the_steps_seat_on_one_task_uses_the_cells_classes
# DCU15 (DCU-12, afb95 r4 N1) every minute's refusals fall in one row
kc '    let minute = now_ms / MINUTE_MS;' \
   '    let minute = now_ms / MINUTE_MS / 1_000_000;' \
   refusals_in_a_minute_are_counted_in_one_row
# DCU16 (DCU-15, 18992 r1 L1) a classless act opens the file
kc $'    if tool_class(act).is_empty() {\n        return Gate::Free;\n    }\n    let db = match open() {' \
   $'    let db = match open() {' \
   a_classless_act_never_opens_the_file
# DCU17 (DCU-15, R25) the file not open lets a push on
kc '            return no(Why::FlowUnread, None, None);' \
   '            return Gate::Free;' \
   a_classless_act_never_opens_the_file
# DCU18 (DCU-16, afb95 r3 L2) a push let through is answered by the gate, never reaching the window
kc '        Gate::Free | Gate::Through(_) => None,' \
   $'        Gate::Free => None,\n        Gate::Through(_) => Some(StatusCode::OK.into_response()),' \
   a_dry_run_keeps_the_act_and_hands_it_to_no_other_gate
# DCU19 (DCU-13, afb95 r3 L3) a seat at the 問你 proposes a cell
kc '    if at_a_guard(db, seat).map_err(read_failed)? {' \
   '    if at_a_guard(db, seat).map_err(read_failed)? && seat.is_empty() {' \
   the_ask_is_the_pages_only
# DCU20 (DCU-14, aeb5c r1 L3) a proposal past 8 KiB is read
kc '        .is_some_and(|b| b.to_string().len() > PROPOSAL_BYTES)' \
   '        .is_some_and(|b| b.to_string().len() > PROPOSAL_BYTES * 4)' \
   a_proposal_is_shown_with_its_classes_and_taken_as_shown
# DCU21 (DCU-17, R33) a host or site seat is given the cell
kc '    if !powers_fit(m.as_deref(), &declared, ALLOW) {' \
   '    if !powers_fit(m.as_deref(), &declared, ALLOW) && declared.is_empty() {' \
   a_seat_with_powers_is_not_given_the_cell
# DCU22 (DCU-17, R33) a site seat counts as having no powers
kc '    } else if crate::site_seat::mode_may_site(mode) {' \
   '    } else if crate::site_seat::mode_may_site(mode) && mode.is_none() {' \
   a_seat_with_powers_is_not_given_the_cell
# DCU23 (DCU-18, aeb5c r1 M2) dry_run writes the version
kc '    if b.dry_run {' \
   '    if b.dry_run && b.base_version < 0 {' \
   a_change_lists_what_uses_the_cell_then_keeps_a_version
# DCU24 (DCU-18, aeb5c r1 M2) only the first rulebook using the cell is listed
kc '            out.graphs.push(rulebook_graph_ref(&v.rulebook));' \
   $'            out.graphs.push(rulebook_graph_ref(&v.rulebook));\n            break;' \
   a_change_lists_what_uses_the_cell_then_keeps_a_version

# DCU25 (DCU-16, afb95 r3 L1) the gate is not in seat_input's seat arm
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
   $'            if let Some(r) = crate::dev_flow_custom::flow_tool_gate(&st, &key, &body).await {\n                return r;\n            }\n' \
   '' \
   --expect-fail the_gate_sits_where_a_seat_posts \
   -- cargo test -p aibd --locked --lib dev_flow_custom::tests::
# DCU26 (DCU-2, aeb5c r1 L1) a rulebook edit is kept without its 問你s
python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs \
   $'            let cells = crate::dev_flow_custom::guarded(&db, cells)?;\n' \
   '' \
   --expect-fail guard_cells_puts_one_ask_right_before_and_clears_orphans \
   -- cargo test -p aibd --locked --lib dev_flow_custom::tests::
# DCU27 (DCU-13, afb95 r3 L3) a seat's ticket at the 問你 is let on
python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs \
   '        if w.kind.as_deref() == Some(KIND_ASK) && matches!(f.filer, Filer::Seat(_)) {' \
   '        if w.key.is_none() && w.kind.as_deref() == Some(KIND_ASK) && matches!(f.filer, Filer::Seat(_)) {' \
   --expect-fail the_ask_is_the_pages_only \
   -- cargo test -p aibd --locked --lib dev_flow_custom::tests::

# DCU28 (DCU-S1) a version 18 file is not brought to the custom version
ks '    if from < V_CUSTOM {' \
   '    if from < V_CUSTOM && from < 0 {' \
   a_version_18_file_comes_to_the_custom_version_with_every_table
# DCU29 (DCU-S5, aeb5c r3 N1) a step into a custom cell keeps no version
ks '    if !custom::step_custom_in(tx, w)? {' \
   '    if w.step.id.is_empty() && !custom::step_custom_in(tx, w)? {' \
   a_step_into_a_custom_cell_keeps_its_version_and_the_yes_is_one_write
# DCU30 (DCU-S4, afb95 r4 N1) a refusal's count jumps
python3 -I scripts/knife.py crates/aib-store/src/flow.rs \
   '        &format!("WHEN NOT (NEW.times = OLD.times + 1 AND {fixed})"),' \
   '        &format!("WHEN NOT (NEW.times >= OLD.times AND {fixed})"),' \
   --expect-fail refusals_in_a_minute_are_one_row_that_counts \
   -- cargo test -p aib-store --locked --lib flow::custom::tests::
# DCU31 (DCU-S3, afb95 r3 L4) a proposal is taken with another SHA-256
ku '    if kept != f.sha256 {' \
   '    if kept != f.sha256 && f.sha256.is_empty() {' \
   proposals_are_limited_and_taken_once_as_shown
# DCU32 (DCU-S3, aeb5c r1 L3) a sixth open proposal is taken
ku '            if open >= limits.open_max {' \
   '            if open > limits.open_max {' \
   proposals_are_limited_and_taken_once_as_shown

# ---- 2.4 流程檔打不開要讓人看到 (做法 r3 §4) ----
# DCU33 (DCU-18) the flag never goes up
kc '    file_read(flag, store, unread);' '    file_read(flag, store, unread && act.is_empty());' \
   a_dry_record_not_kept_is_not_a_file_unread
# DCU34 (DCU-18) the flag never comes down
kc '        self.0.swap(unread, Ordering::SeqCst) != unread' \
   '        unread && !self.0.swap(true, Ordering::SeqCst)' \
   a_file_that_does_not_read_is_told_once_and_so_is_its_return
# DCU35 (DCU-18, test 2c) told at every refusal, not at a change
kc '    if !flag.put(unread) {' '    if !flag.put(unread) && !unread {' \
   a_file_that_does_not_read_is_told_once_and_so_is_its_return
# DCU36 (DCU-18, test 3) the event brings more than the word
kc '        json!({ "unreadable": unread }),' '        json!({ "unreadable": unread, "why": opened().err() }),' \
   a_file_that_does_not_read_is_told_once_and_so_is_its_return
# DCU37 (DCU-19, test 2a) an act with no class puts the flag down
kc $'    if tool_class(act).is_empty() {\n        return Gate::Free;\n    }\n    let db = match open() {' \
   $'    if tool_class(act).is_empty() {\n        file_read(flag, store, false);\n        return Gate::Free;\n    }\n    let db = match open() {' \
   an_act_that_reads_nothing_leaves_the_flag
# DCU38 (DCU-20, test 2b) a dry record not kept puts the flag up
kc '            if !keep_dry(&db, act, t) {' \
   '            if !keep_dry(&db, act, t) { file_read(flag, store, true);' \
   a_dry_record_not_kept_is_not_a_file_unread
# DCU39 (DCU-21, afb95 r2 M1) a file that does not read is said as ok
kc '    if open && !unread {' '    if open && (!unread || open) {' \
   the_version_always_says_whether_the_file_reads
# DCU40 (DCU-21, test 1) the version says it only while the plugin is on
python3 -I scripts/knife.py crates/aibd/src/workspace.rs \
   '    body["dev_flow_file"] = json!(crate::dev_flow_custom::file_state());' \
   '    if crate::dev_flow::plugin_on() { body["dev_flow_file"] = json!(crate::dev_flow_custom::file_state()); }' \
   --expect-fail the_version_always_says_whether_the_file_reads \
   -- cargo test -p aibd --locked --lib dev_flow_custom::tests::
# DCU41 (ws-static 15k-2) the page draws nothing
python3 -I scripts/knife.py apps/web/dist/ws.js \
   "S.version.dev_flow_file === 'unreadable' ?" "S.version.dev_flow_file === 'broken' ?" \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# DCU42 (DCU-23; 2.4.6, afb95 condition 1) another task the tester writes or reviews is not counted
kc '    if tasks.iter().any(|t| !tested.contains(t)) {' \
   '    if tasks.iter().all(|t| !tested.contains(t)) {' \
   a_tester_with_another_task_in_hand_has_no_tools
# DCU43 (DCU-24; condition 2) in two cells, the first one counts
kc '        [_, _, ..] => Err(Why::TwoTasksOpen),' \
   '        [one, _, ..] => tasks.iter().find(|t| *t == one).ok_or(Why::CellUnknown),' \
   a_tester_in_two_cells_has_no_tools
# DCU44 (DCU-22) standing in no cell, the tester is outside the flow
kc '        Err(why) => return Ok(no(why, None, None)),' \
   $'        Err(Why::NoCellNow) => return Ok(Gate::Free),\n        Err(why) => return Ok(no(why, None, None)),' \
   a_tester_acts_on_the_one_task_it_stands_in
# DCU45 (DCU-25; afb95 on 0f92ae0ed) every task put aside, the seat is outside the flow
kc '            Some(item) => Gate::Refused(Refusal {' \
   '            Some(item) if !item.is_empty() => Gate::Free, Some(item) => Gate::Refused(Refusal {' \
   a_seat_whose_tasks_are_put_aside_is_not_outside_the_flow
# DCU46 (DCU-26; afb95 2.4.6 r3) whose yes it was is not looked at
kc '    if !db.yes_is_to(item, &step.id, &worker)? {' \
   '    if !db.yes_is_to(item, &step.id, &worker)? && version < 0 {' \
   a_yes_for_another_seat_gives_no_tools
# DCU47 (DCU-27) the writer's powers are looked at, whoever works the cell
kc '    let Some(seat) = worker.and_then(|w| w.seat) else {' \
   '    let Some(seat) = worker.and(db.writer(item).map_err(read_failed)?) else {' \
   the_powers_looked_at_are_those_of_the_seat_that_works_the_cell

# ---- FLOW 2.4.4: the person's own cell in the flow (做法 r4 §6) ----
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kk() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_desk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_rulebook.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_; }
kg() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kf() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_custom.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kw() { python3 -I scripts/knife.py crates/aib-store/src/flow/custom.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
# DFO1 (item 1) the cell's place is not checked
kr '        if c.kind == KIND_CUSTOM && !own_cell_fits(cells, i) {' \
   '        if c.kind == KIND_CUSTOM && !own_cell_fits(cells, i) && cells.is_empty() {' \
   an_own_cell_goes_where_the_flow_stops_at_it
# DFO2 (item 2) a cell that asks to be reviewed is taken and not reviewed
kf '    if b.review {' '    if b.review && b.name.is_empty() {' \
   an_own_cell_goes_where_the_flow_stops_at_it
# DFO3 (item 2) a cell given to a named AI is taken and worked by another
kf '    if b.ai.brand.is_some() || b.ai.model.is_some() {' \
   '    if b.ai.brand.is_none() && b.ai.model.is_some() {' \
   an_own_cell_goes_where_the_flow_stops_at_it
# DFO4 (item 3) one own cell walked is every own cell walked: seen with three of them or more, the
#      step just left not written yet as it is asked (001c4 on 92c196820)
kr '        } else if w.from_key == key && !w.hand_in {' \
   '        } else if !key.is_empty() && w.from == KIND_CUSTOM && !w.hand_in {' \
   its_cells_are_walked_one_by_one_on_tests_aib_heard
# DFO5 (item 4) a send-back forgets no cell walked
kr '        if w.back || (w.hand_in && after) {' '        if w.hand_in && after {' \
   a_task_sent_back_to_the_plan_walks_its_front_cell_again
# DFO6 (item 4a) out of a front cell to 寫程式 is always a send-back
kr '        "plan" | "code" if !named => handed,' \
   '        "plan" | "code" if !named => handed || !to.is_empty(),' \
   an_own_cells_steps_are_read_by_the_task_and_the_round
# DFO7 (item 4c) an ok is always past 寫程式
kt '            past_code: handed,' '            past_code: true,' \
   a_task_stops_at_its_own_cells_and_goes_on_by_its_writers_ok
# DFO8 (item 4c) an ok is never past 寫程式
kt '            past_code: handed,' '            past_code: false,' \
   a_cell_moved_across_the_code_does_not_change_whether_it_is_handed_in
# DFO9 (item 4d) the cell moved past 寫程式 takes its task past it
kt '            if p.at > code || (p.at == code && !p.exact) {' \
   '            if p.at > code && !p.exact {' \
   a_cell_moved_across_the_code_does_not_change_whether_it_is_handed_in
# DFO10 (item 4b) the work changed in the cell is not looked at
kt '        if now != want {' '        if now != want && now.is_empty() {' \
   a_guarded_cell_asks_again_when_the_work_changed
# DFO11 (item 4b) handed in again, the person's old yes stands
kt '            let mv = own_guard(w).map(' \
   '            let mv = own_guard(w).filter(|g| g.key.is_empty()).map(' \
   a_guarded_cell_asks_again_when_the_work_changed
# DFO12 (item 4c) no done is taken in a back cell
kt '        let again = in_own || rb::HANDED_KINDS.contains(&kind.as_str());' \
   '        let again = rb::HANDED_KINDS.contains(&kind.as_str());' \
   a_done_filed_again_in_an_own_cell_stays_in_it
# DFO13 (item 4f) the 不對 is not known in an own cell
kt '        let own = rb::is_own(kind) && rb::handed(&w.mine(&snap, item));' \
   '        let own = kind.is_empty() && rb::handed(&w.mine(&snap, item));' \
   a_not_ok_in_an_own_cell_sends_the_task_back
# DFO14 (item 5) the small item's 驗收 does not wait for a task in an own cell
kg '            let own = crate::dev_flow_steps::in_own_handed(db, &snap, &t)?;' \
   '            let own = crate::dev_flow_steps::in_own_handed(db, &snap, &t)? && t.is_empty();' \
   a_small_item_waits_for_the_task_in_an_own_cell
# DFO15 (item 4e) a task in an own cell is not in its writer's hand
kt '                CODE | KIND_CUSTOM => &mut out.code,' '                CODE => &mut out.code,' \
   a_small_item_waits_for_the_task_in_an_own_cell
# DFO16 (item 7) a not_ok moves the task
kt '        if r.result != REPORT_OK {' '        if r.result != REPORT_OK && r.said.is_empty() {' \
   a_task_stops_at_its_own_cells_and_goes_on_by_its_writers_ok
# DFO17 (item 7) the limit of not_ok stops an ok
kw '            if !tester && !ok && not_ok_in(&tx, &r.row.step)? >= r.not_ok_max {' \
   '            if not_ok_in(&tx, &r.row.step)? >= r.not_ok_max {' \
   twenty_not_ok_a_step_and_an_ok_after_them
# DFO18 (item 8) another seat reports the cell
kt '        if worker.as_deref() != Some(seat) {' \
   '        if worker.as_deref() != Some(seat) && seat.is_empty() {' \
   a_task_stops_at_its_own_cells_and_goes_on_by_its_writers_ok
# DFO19 (item 4g) nobody is told after the person's yes
kn '            KIND_CUSTOM if s.handed => Ask::After(DO_REPORT, done),' \
   '            KIND_CUSTOM if s.handed => Ask::Rest,' \
   a_guarded_cell_asks_again_when_the_work_changed
# DFO20 (item 4g) a letter a stop lost stays lost
kk '        for due in self.db.calls_unsent(seat)? {' \
   '        for due in self.db.calls_unsent(seat)?.into_iter().take(0) {' \
   a_lost_call_to_an_own_cell_is_made_again_once
# DFO21 (item 5a) a held move goes on with no ok kept
kt '            if !m.back && !to_guard {' '            if !m.back && !to_guard && m.to.is_empty() {' \
   a_lost_call_to_an_own_cell_is_made_again_once
# DFO22 (item 11) the event carries what was said
kf '    let mut v = json!({ "item": r.item, "step": r.step, "result": r.result });' \
   '    let mut v = json!({ "item": r.item, "step": r.said, "result": r.result });' \
   a_task_stops_at_its_own_cells_and_goes_on_by_its_writers_ok
# DFO23 (item 9) a cell changed to be reviewed is walked past
kt '        self.only_what_is_joined(&o)?;' \
   '        if r.said.is_empty() { self.only_what_is_joined(&o)?; }' \
   a_report_is_refused_aside_and_where_the_cell_asks_more
# DFO24 (item 8) a task put aside takes a report
kw '            if aside_in(&tx, &r.row.item)? {' \
   '            if aside_in(&tx, &r.row.item)? && r.row.id.is_empty() {' \
   a_report_is_refused_aside_and_where_the_cell_asks_more
# DFO24b (001c4 on 83027e205) one put aside by the older way is taken on
python3 -I scripts/knife.py crates/aib-store/src/flow.rs \
   $'        if skipped {\n            return Ok(true);' \
   $'        if skipped && id.is_empty() {\n            return Ok(true);' \
   --expect-fail a_report_is_refused_aside_and_where_the_cell_asks_more \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DFO25 (18992 r3 N1) a done filed after the comparing is not seen
kw '            if r.row.done.is_some()' \
   '            if r.row.done.is_none()' \
   a_report_and_its_step_are_one_write
# DFO26 (item 6) the row stays when its step is not written
kw '                if !move_in(&tx, w)? {' \
   '                if !move_in(&tx, w)? && w.step.id.is_empty() {' \
   a_report_and_its_step_are_one_write
# DFO27 (item 5a) the small item is not read again
kt '            Some(done) if !asked => Some(self.gate_of(r.item, r.now, &others, &next, done)?),' \
   '            Some(done) if !asked => Some(self.gate_of(r.item, r.now, &others, &next, done)?).filter(|g| g.others.is_empty()),' \
   a_report_and_its_step_are_one_write
# DFO28 (item 4b, afb95 r4 L2) a done filed after the yes leaves the gate open
kc '    if db.latest_done(item)?.map(|d| d.id) != answer.and_then(|a| a.done) {' \
   '    if db.latest_done(item)?.is_none() && answer.and_then(|a| a.done).is_some() {' \
   a_done_filed_after_the_yes_shuts_the_gate
# DFO29 (aeb5c r3 L2) the writer named while the task stands in the cell is not told
kk '        if changes && (status == StatusCode::OK || status == StatusCode::CONFLICT) {' \
   '        if changes && seat.is_some() && status != StatusCode::ACCEPTED {' \
   a_lost_call_to_an_own_cell_is_made_again_once
# DFO30 the step does not say what the cell asks
kt '            let (words, version) = rd(self.cell_prompt(&item.id, &m.to))?;' \
   '            let (_, version) = rd(self.cell_prompt(&item.id, &m.to))?; let words = String::new();' \
   a_task_stops_at_its_own_cells_and_goes_on_by_its_writers_ok
# DFO31 (item 4h) a task at the 問你 is not among what waits for the person
python3 -I scripts/knife.py crates/aibd/src/dev_flow_waiting.rs \
   '        if !queued && awaits_yes(db, &step).map_err(unread(GUARD))? {' \
   '        if queued && awaits_yes(db, &step).map_err(unread(GUARD))? {' \
   --expect-fail a_guarded_cell_asks_again_when_the_work_changed \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DFO32 (item 13) the page does not say the words are an AI's
python3 -I scripts/knife.py apps/web/dist/dev-flow-custom.js \
   "r.result === 'ok' ? W.rep_ok : W.rep_not_ok" "''" \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# DFO33 (afb95 r4 N4) the yes is shown as if the tools then worked
python3 -I scripts/knife.py apps/web/dist/dev-flow-custom.js \
   "    box.appendChild(el('p', 'dfat', W.yes_note));" "" \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# DFO34 (item 13) the person's own cells are not in the list
python3 -I scripts/knife.py apps/web/dist/dev-flow.js \
   "      for (const x of RB.own) {" "      for (const x of []) {" \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser

# DFO35 (item 5a) an ok said again while its move waits is a second row
kw '.filter(|b| ok && b.result == REPORT_OK && b.done == r.row.done);' \
   '.filter(|b| ok && b.result != REPORT_OK && b.done == r.row.done);' \
   an_ok_said_with_too_little_space_goes_on_when_there_is_room
# DFO36 (item 5a) the held move names the task's last ticket, a hand-in to whoever reads it
kt '                ticket = None;' '                ticket = ticket.filter(|t| !t.is_empty());' \
   an_ok_said_with_too_little_space_goes_on_when_there_is_room
# DFO37 (afb95 2.3.5 N1) a 不對 whose ticket is lost lights 合回
kt '    out.lit = !lost && !sent_back && out.passed.len() >= out.need;' \
   '    out.lit = (!lost || out.need > 0) && !sent_back && out.passed.len() >= out.need;' \
   a_no_with_no_ticket_darkens_a_lit_merge

# DFO38 (afb95 2.4.4 code L1) the step keeps a version its words are not of
kw '    if w.own.as_ref().is_some_and(|own| *own != latest.id) {' \
   '    if w.own.as_ref().is_some_and(|own| *own != latest.id && latest.version < 1) {' \
   the_words_of_an_own_cell_are_of_the_version_kept
# DFO39 (afb95 2.4.4 code L1) the step does not say which version its words are of
kt '            (words, Some(version))' '            (words, Some(version).filter(String::is_empty))' \
   the_words_of_an_own_cell_are_of_the_version_kept
# DFO40 (afb95 2.4.4 code N1) the writer is not looked at again when the report is kept
kw '            let Some(worker) = worker.filter(|w| w.seat.as_ref() == Some(&r.row.seat)) else {' \
   '            let Some(worker) = worker.filter(|w| w.seat.is_some()) else {' \
   a_report_of_the_writer_before_is_not_kept

# DFO4C (2.4.6 §1) the report of a seat the yes was not for leaves the task where it is
kt '        if rd(self.yes_stands(&r.item.id, &o.w))? {' \
   '        if rd(self.yes_stands(&r.item.id, &o.w))? || true {' \
   a_yes_for_the_writer_before_is_asked_again

# TSW1 (2.4.6 §1) the tester's cell is the writer's to read and report
kt '            Works::Tester => rd(self.db.tester(item))?,' \
   '            Works::Tester => rd(self.db.writer(item))?,' \
   a_testers_cell_is_the_testers_and_the_head_is_the_writers
# TSW2 (2.4.6 §1) the head of the one that reports is compared
kt '        let head = self.inspect.head_now(&writer);' \
   '        let head = self.inspect.head_now(r.seat);' \
   a_testers_cell_is_the_testers_and_the_head_is_the_writers
# TSW3 (2.4.6 §1) the writer's head that moved is not kept
kt '            if writer != r.seat {' '            if writer.is_empty() {' \
   a_testers_cell_is_the_testers_and_the_head_is_the_writers
# TSW4 (2.4.6 §1) the time of a tester's cell stays the writer's
kt '        if !from && !to {' '        if !from && !to || m.passed.is_none() {' \
   the_time_of_a_testers_cell_is_the_testers
# TSW5 (2.4.6 §1) the time of the seat the task leaves goes on
kt '                let left = open.iter().filter(|r| r.run == run && r.who == left);' \
   '                let left = open.iter().filter(|r| r.run == run && r.who == left && r.id.is_empty());' \
   the_time_of_a_testers_cell_is_the_testers
# TSW6 (2.4.6 §1) the tester is taken off the task of its own
kt '        if self.given {' '        if self.given && self.seat.is_empty() {' \
   the_time_of_a_testers_cell_is_the_testers
# TSW7 (18992 on 2e77ccee8 L1) by the writer's done filed again
kt '        if self.given {' '        if self.given && self.passed.is_some() {' \
   the_time_of_a_testers_cell_is_the_testers
# TSW8 (18992 on fccdd8197 L1) a kept step is taken for the tester's own
kt '            MovedBy::HandIn => writer.clone(),' '            MovedBy::HandIn => m.seat.clone(),' \
   a_held_done_let_go_takes_no_tester_off_its_own_task
# TSW9 (DFT61 red on f6d4d9d11) a done held for room takes the tester off its own task at once
kt '        let own = m.steals();' '        let own = true;' \
   a_held_done_let_go_takes_no_tester_off_its_own_task
# TSW10 (afb95 on fe76c4627 L2) the writer's time goes on while its done waits for room
kt '        let left = m.passed.as_deref().map(who_of);' '        let left: Option<String> = None;' \
   a_held_done_is_nobodys_work_and_the_tester_waits_once_it_is_free
# TSW11 (18992 on fe76c4627 N1) the tester's wait begins at the next start only
kt '                r.spans_moved();' '                let _ = r;' \
   a_held_done_is_nobodys_work_and_the_tester_waits_once_it_is_free
# TSW12 (afb95 on fe76c4627 L1) the board says a task held for room is at work
python3 -I scripts/knife.py crates/aibd/src/dev_flow_board.rs \
   '    if going && crate::dev_flow_resource::held_here(db, item)? {' \
   '    if !going && crate::dev_flow_resource::held_here(db, item)? {' \
   --expect-fail a_held_done_is_nobodys_work_and_the_tester_waits_once_it_is_free \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::testers::
# TSW13 (afb95 on fe76c4627 N1) the seat's own step does not take it off the other task
kt '        let own = m.steals();' '        let own = false;' \
   a_seats_own_held_done_is_what_it_waits_for
km() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aibd --locked --lib dev_flow_; }
# TSW14 (18992 on b3f151afa6 L1) a mark of a cell the task left still says it waits
km crates/aibd/src/dev_flow_resource.rs '    Ok(step.is_none_or(|s| s.to_cell == m.from_cell))' \
   '    Ok(step.is_none_or(|s| s.to_cell == m.from_cell || !m.from_cell.is_empty()))' \
   what_left_the_cell_it_was_held_in_waits_for_no_room
# TSW15 (the same) the tester waits for room for a task put aside
km crates/aibd/src/dev_flow_resource.rs '            if !aside.contains(&m.item) && stands(&self.db, &m)? {' \
   '            if (!aside.contains(&m.item) || !m.item.is_empty()) && stands(&self.db, &m)? {' \
   what_is_put_aside_while_held_is_waited_for_by_nobody
# TSW16 (18992 on b3f151afa6 L2) a seat that waits goes to the other task it is held for
km crates/aibd/src/dev_flow_resource.rs '                Some(r) if r.run != run => false,' \
   '                Some(r) if r.run != run => kind_of(&r.kind) == SpanKind::WaitResource,' \
   one_seat_held_twice_waits_for_one_of_them
# TSW17 (afb95 on e97817e56b L1) handed in again with an old wait on record, it is never reviewed
km crates/aibd/src/dev_flow_resource.rs '            Some(l) if l.state == MARK_WAITING => stands(&self.db, l)?,' \
   '            Some(l) if l.state == MARK_WAITING => stands(&self.db, l)? || !l.id.is_empty(),' \
   what_left_the_cell_it_was_held_in_waits_for_no_room

# DFO41 (18992 2.4.4 code M1) a cell in a rulebook comes to ask for a review
kf '    if !used.graphs.is_empty() {' '    if used.graphs.len() > 99 {' \
   a_report_is_refused_aside_and_where_the_cell_asks_more
# DFO42 (18992 2.4.4 code M1) the person changes the cell back and the task stays stuck
kt '        if !unread && rd(asks(None))?.is_none() {' \
   '        if !unread && rd(asks(None))?.is_none() && o.version < 1 {' \
   a_report_is_refused_aside_and_where_the_cell_asks_more
# DFO43 (18992 2.4.4 code L1) an ok about the done before takes the task on
kt '        Ok(r.done.is_none() || self.db.latest_done(item)?.map(|d| d.id) == r.done)' \
   '        Ok(r.done.is_none() || self.db.latest_done(item)?.is_some())' \
   a_held_ok_is_not_for_the_work_handed_in_after_it
# DFO44 (18992 2.4.4 code L1) an ok about the new done is not kept: the task never goes on
kw '.filter(|b| ok && b.result == REPORT_OK && b.done == r.row.done);' \
   '.filter(|b| ok && b.result == REPORT_OK);' \
   a_held_ok_is_not_for_the_work_handed_in_after_it

# DFO45 (aeb5c 2.4.4 code r2 M1) an ok about new work goes on with the yes to the work before
kt '            Some(guard) => guard,' \
   $'            Some(guard) if guard.key.is_empty() => guard,\n            Some(_) => rd(self.next_of(&snap, r.item, &o.w, &from, way))?,' \
   an_ok_about_new_work_goes_to_the_ask_first
# DFO57 (aeb5c 2.4.4 code r2 M1) a held step goes on with the yes to the work before
kt '            if let (false, Some(guard)) = (asked, rd(self.ask_first(&item.id, &w))?) {' \
   '            if let (true, Some(guard)) = (asked, rd(self.ask_first(&item.id, &w))?) {' \
   a_held_ok_is_not_for_the_work_handed_in_after_it
# DFO46 (aeb5c 2.4.4 code L3) room again before the row is there: nobody makes the move
kt '            Ok(_) => self.move_on(step),' '            Ok(_) => {}' \
   room_again_before_the_row_of_an_ok_still_takes_it_on
# DFO47 (item 4d3) a front cell stops a task that handed in long ago
kt '            after == way.past_code && (way.hand_in || !walked)' \
   '            (after == way.past_code || !after) && (way.hand_in || !walked)' \
   a_front_cell_added_after_the_hand_in_is_not_stopped_at
# DFO48 (item 4e) a task at the 問你 is in its writer's hand
kt '                CODE | KIND_CUSTOM => &mut out.code,' \
   '                CODE | KIND_CUSTOM | KIND_ASK => &mut out.code,' \
   a_task_at_the_ask_leaves_its_writer_free_and_takes_a_not_ok
# DFO49 (item 5) a task in an own cell is past its part: the small item is reviewed without it
kt 'const UNIT_HANDED: [&str; 3] = [REVIEW, REVIEW_PERSON, LOOKBACK];' \
   'const UNIT_HANDED: [&str; 4] = [REVIEW, REVIEW_PERSON, LOOKBACK, KIND_CUSTOM];' \
   a_small_item_waits_for_the_task_in_an_own_cell
# DFO50 (item 5) the 補審 count takes a task in a back cell as not handed in
kr '            Some(k) if is_own(&k) => handed(' '            Some(k) if is_own(&k) => k.is_empty() && handed(' \
   a_task_in_a_back_cell_counts_as_handed_in_for_a_review_put_back
# DFO51 (item 8) a report is taken while a rollback runs
kt '        if rd(self.db.rollback_running(&r.item.project))?.is_some() {' \
   '        if rd(self.db.rollback_running(&r.item.project))?.is_some() && r.said.is_empty() {' \
   a_report_is_refused_in_a_rollback_and_with_odd_characters
# DFO52 (afb95 r4 L1) control and direction characters in a report are taken
kf '    if !words_ok(&b.said, SAID_MAX, false) {' '    if b.said.is_empty() {' \
   a_report_is_refused_in_a_rollback_and_with_odd_characters
# DFO53 (item 4b) a head that cannot be read is taken as the same
kt '        let head = self.inspect.head_now(&writer);' \
   '        let head = self.inspect.head_now(&writer).or_else(|e| want.clone().ok_or(e));' \
   a_guarded_cell_asks_again_when_the_work_changed
# DFO54 (item 4g) a cell's key of 40 characters gets no note
python3 -I scripts/knife.py crates/aibd/src/dev_flow_resume.rs \
   '    (1..=crate::dev_flow_rulebook::KEY_MAX).contains(&s.len())' '    (1..=32).contains(&s.len())' \
   --expect-fail a_note_goes_only_with_ids_of_its_shape \
   -- cargo test -p aibd --locked --lib dev_flow_resume::tests::
# DFO55 (item 12) a version 20 file gets no table for the reports
ks '    if from < V_REPORT {' '    if from < V_REPORT && from < 0 {' \
   a_version_20_file_comes_to_the_reports_version_with_its_rows
# DFO56 (item 12) a report can be rewritten: its triggers are not made
ks '        triggers_of(tx, V_REPORT)?;' '' \
   a_version_20_file_comes_to_the_reports_version_with_its_rows

# ---- 2.4.6 (做法 r9, r11): the tasks another seat tests ----
tn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::testers::; }
ts() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::testers::; }
td() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_read.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::testers::; }
tf() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_custom.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::testers::; }
tw() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_not_run.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::testers::; }
# DFK1 nobody is let in when a place is free
ts '            match self.goes_in(&w) {' '            match if w.id.is_empty() { self.goes_in(&w) } else { Ok(false) } {' \
   the_tasks_of_one_tester_are_tested_one_after_another
# DFK2 the tester is not called
tn '                want.extend(p.tests(seat, id)?);' '                let _ = p.tests(seat, id)?;' \
   the_tasks_of_one_tester_are_tested_one_after_another
# DFK3 (aeb5c on r11 M1) one said not ok waits for its tester: its writer is not called
tn '            Some(Testing::Failed) => return Ok(Ask::Back(DO_DONE)),' \
   '            Some(Testing::Failed) => return Ok(Ask::Rest),' \
   a_done_said_not_ok_goes_back_to_its_writer_and_waits_again
# DFK4 (afb95 on r11 L5) the one that reviews it is told what the tester said: two guards, both off
# (the second alone is DFK18's)
td $'    if role == Reads::Writer {\n        // 2.4.6 做法 r11 §6: another seat\'s words, to the one that writes the task now only\n        let failed = if writes {' \
   $'    if role == Reads::Writer || !seat.is_empty() {\n        // 2.4.6 做法 r11 §6: another seat\'s words, to the one that writes the task now only\n        let failed = if writer.is_some() {' \
   a_done_said_not_ok_goes_back_to_its_writer_and_waits_again
# DFK5 a done to be tested again is reviewed meanwhile
ts '    if db.tester_wait(item)?.is_some_and(|w| w.why == WAIT_AGAIN) {' \
   '    if db.tester_wait(item)?.is_some_and(|w| w.why == WAIT_AGAIN && w.id.is_empty()) {' \
   a_done_said_not_ok_goes_back_to_its_writer_and_waits_again
# DFK6 (18992 on r11 L3) the time of the tester before goes on
tw '    let its = open.filter(|s| s.who == who && s.run == run);' \
   '    let its = open.filter(|s| s.who == who && s.run != run);' \
   another_tester_takes_the_task_over_and_is_asked_about
# DFK7 a task with no tester is in no list
tn '        out.retain(|n| begun || n.holds_writer);' \
   '        out.retain(|n| begun && n.holds_writer);' \
   tasks_with_no_tester_are_one_thing_to_name
# DFK8 the writer of a task on its way to its tester claims another one
tn '            if let Some(waits) = waits {' '            if let Some(waits) = waits.filter(|_| id.is_empty()) {' \
   the_tasks_of_one_tester_are_tested_one_after_another
# DFK9 (18992 on r11 L2) only a cell of a tester's is gone into from a wait
ts '        if self.db.tester_room(&item.id, &book, &next.key)? != Room::Free {' \
   '        if self.db.tester(&item.id)?.is_none() || self.db.tester_room(&item.id, &book, &next.key)? != Room::Free {' \
   a_wait_ends_when_the_cell_is_its_writers

# DFK10 (18992 on 5b0e160f4 M1) a hand-in held for room goes where its kept step says
ts '        let held = !again && !back && handed && rd(self.done_to_walk(&snap, &item.id))?;' \
   '        let held = again && !back && handed && rd(self.done_to_walk(&snap, &item.id))?;' \
   a_done_held_for_room_is_tested_all_the_same
# DFK11 (18992 on 5b0e160f4 M1) the writer reports past a done of its own held for room
ts '            || (wrote && rd(to_be_tested(&self.db, &snap, &r.item.id))?)' \
   '            || (wrote && r.now.is_empty() && rd(to_be_tested(&self.db, &snap, &r.item.id))?)' \
   a_done_held_for_room_is_tested_all_the_same
# DFK12 (afb95 on 5b0e160f4 M1) a small item is reviewed while a done of it is to be tested
ts '            if w.kind.as_deref() != Some(LOOKBACK) || to_be_tested(&self.db, snap, t)? {' \
   '            if w.kind.as_deref() != Some(LOOKBACK) || (t.is_empty() && to_be_tested(&self.db, snap, t)?) {' \
   a_small_items_review_waits_for_the_done_to_be_tested
# DFK13 (aeb5c on 5b0e160f4 L3) an ok that waits for the tester says it moved
tf '            "moved_to": to.as_ref().filter(|_| got.moved),' \
   '            "moved_to": to.as_ref().filter(|_| got.moved || !r.id.is_empty()),' \
   an_ok_that_waits_for_the_tester_says_it_did_not_move
# DFK14 (18992 on 5b0e160f4 L1) what a seat says where the task waits sends it back to the 問你
ts '        if rd(self.db.tester_wait(&r.item.id))?.is_some()' \
   '        if r.now.is_empty() && rd(self.db.tester_wait(&r.item.id))?.is_some()' \
   a_report_made_while_the_task_waits_loses_it_no_turn
# DFK15 (aeb5c on 5b0e160f4 M3) a seat put away still tests
tn '        Ok(tester.is_none_or(|t| self.folders.gone.contains(&t)))' \
   '        Ok(tester.is_none_or(|t| self.folders.gone.contains(&t) && t.is_empty()))' \
   tasks_of_a_tester_put_away_have_another_one_named
# DFK16 (aeb5c on 5b0e160f4 M3) and tasks go in for it
ts '        if tester.is_some_and(|s| self.call.gone(&s)) {' \
   '        if tester.is_some_and(|s| self.call.gone(&s) && s.is_empty()) {' \
   tasks_of_a_tester_put_away_have_another_one_named
# DFK17 (aeb5c on 5b0e160f4 L2) a done that failed is handed in again only with other work
ts '            if same && !rd(self.tested_again(&f.item.id))? {' \
   '            if same && !(rd(self.tested_again(&f.item.id))? && f.id.is_empty()) {' \
   a_done_that_failed_is_handed_in_again_as_it_is
# DFK18 (afb95 on 5b0e160f4 L2) a writer before it is told what the tester said
td '    let writes = role == Reads::Writer && writer.as_deref() == Some(seat);' \
   '    let writes = role == Reads::Writer && (writer.as_deref() == Some(seat) || writer.is_some());' \
   a_done_that_failed_is_handed_in_again_as_it_is
# DFK19 (afb95 on 5b0e160f4 L1) the work is shown to its tester before and after its turn
tn '            if p.testing(&item.id, &s)? != Some(Testing::In) {' \
   '            if p.testing(&item.id, &s)? != Some(Testing::In) && s.step.is_none() {' \
   the_work_is_shown_to_its_tester_in_the_cell_only
# DFK20 (aeb5c on 5b0e160f4 L1) the next task is claimed while one of the seat's is tested
ts '        if new && !open.tested.is_empty() {' '        if replan && !open.tested.is_empty() {' \
   the_tasks_of_one_tester_are_tested_one_after_another
# DFK21 (aeb5c on 5b0e160f4 L4) with nobody to write it, nobody is asked to name one
tn $'                    nobodys = nobodys.or(Some(id));\n                }\n                continue;' \
   $'                    nobodys = nobodys.or(None);\n                }\n                continue;' \
   a_task_tested_with_nobody_to_write_it_is_the_persons
# DFK22 (aeb5c on 132745838 M2) a first done held for room goes past the one that tests it
ts '        let handed = from_kind == CODE' '        let handed = from_kind == CLAIM' \
   a_first_done_held_for_room_waits_for_its_tester
# DFK23 (aeb5c on 132745838 M3) one put aside while it is tested still holds the next claim
ts '                if named && !layers.out(other, &aside) {' \
   '                if named && (!layers.out(other, &aside) || !seat.is_empty()) {' \
   one_put_aside_while_it_is_tested_holds_no_claim

# ---- 2.4.6 (做法 r9 §2, §3): the receipt a tester's cell asks for ----
rc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_receipt.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib receipt; }
rn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::receipts::; }
rs() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::receipts::; }
ra() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_custom.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::receipts::; }
# DRK1 a receipt of the sandbox, some tests skipped there, passes
rc '    if r.sandbox {' '    if r.sandbox && r.failed > 0 {' what_a_receipt_is_worth
# DRK2 one that ran only some of the tests passes
rc '    if r.narrow {' '    if r.narrow && r.failed > 0 {' what_a_receipt_is_worth
# DRK3 knives asked for and none sent passes
rc '        Proof::Knives if r.knives == 0 => Got::Short("no_knives"),' \
   '        Proof::Knives if r.knives == 0 => Got::Passes,' what_a_receipt_is_worth
# DRK4 a knife not caught passes
rc '        Proof::Knives if r.bit < r.knives => Got::Fails,' \
   '        Proof::Knives if r.bit > r.knives => Got::Fails,' what_a_receipt_is_worth
# DRK5 what did not run is a fail, so the tester is called with nothing to name
rc '                Some(why) => Stand::Person(why.to_owned()),' \
   $'                Some(why) if why.is_empty() => Stand::Person(why.to_owned()),\n                Some(_) => Stand::Ready,' every_reason_of_the_runner_has_its_answer
# DRK6 a head that moved is the person's, who can do nothing about it
rc '                Some("head_not_seat_head") => Stand::Moved,' \
   '                Some("head_not_seat_head_") => Stand::Moved,' every_reason_of_the_runner_has_its_answer
# DRK7 one withdrawn is asked for again by itself
rc '        rr::WITHDRAWN => Stand::Person(rr::WITHDRAWN.to_owned()),' \
   '        rr::WITHDRAWN => ask.clone(),' it_is_asked_for_again_once
# DRK8 one lost is asked for again without end
rc '        if n < TRIES {' '        if n < TRIES * 9 {' it_is_asked_for_again_once
# DRK9 the person's word to ask again is not heard
rc '    let from = rows.iter().rposition(|r| r.state == AGAIN);' \
   '    let from = rows.iter().rposition(|r| r.state == AGAIN && r.run.is_empty());' \
   it_is_asked_for_again_once
# DRK10 a red one is named for an ok
rc '        Got::Fails => return Err("receipt_red"),' '        Got::Fails => {}' \
   a_report_names_a_receipt_that_shows_it
# DRK11 a not ok names one that has no result
rc '    let read = Read::of_row(last).filter(|r| r.result);' \
   '    let read = Some(Read::of_row(last).filter(|r| r.result).unwrap_or_default());' \
   a_report_names_a_receipt_that_shows_it
# DRK12 what was refused before the done was handed in again holds it
rc '    let counts = |r: &ReceiptRow| r.under_way() || r.at >= of.at || passes(r, proof);' \
   '    let counts = |r: &ReceiptRow| r.under_way() || !of.at.is_empty() || passes(r, proof);' \
   a_head_nobody_can_ask_for_is_handed_in_again
# DRK13 another seat named to write it is asked for a receipt it cannot have
rc '    let another = db.writer(item)?.is_some_and(|w| w != of.seat);' \
   '    let another = db.writer(item)?.is_some_and(|w| w != of.seat && w.is_empty());' \
   a_head_nobody_can_ask_for_is_handed_in_again
# DRK14 what is of no seat of the flow is kept
rc '    if db.items_of_seat(&r.seat, Role::Write)?.is_empty() {' \
   '    if db.items_of_seat(&r.seat, Role::Write)?.is_empty() && r.seat.is_empty() {' \
   receipts_of_a_seat_outside_the_flow_are_not_kept
# DRK15 the tester is called before there is a receipt
rn '            Receipt::Ask => Testing::Ask,' '            Receipt::Ask => Testing::In,' \
   the_writer_asks_and_the_tester_names_it
# DRK16 the writer is not called to ask
rn '            Some(Testing::Ask) => return Ok(Ask::After(DO_RECEIPT, done)),' \
   '            Some(Testing::Ask) => return Ok(Ask::After(DO_REPORT, done)),' \
   the_writer_asks_and_the_tester_names_it
# DRK17 what waits for the person is in no list of the person's
rn '                    if matches!(why, Why::Receipt | Why::ReceiptOwner | Why::Later) {' \
   '                    if matches!(why, Why::Later) {' \
   a_receipt_lost_twice_is_the_persons_to_ask_for
# DRK18 an ok is taken with no receipt
rs '            return if ok {' '            return if ok && !r.seat.is_empty() { Ok(None) } else if ok {' \
   the_writer_asks_and_the_tester_names_it
# DRK19 the same work is not handed in again for its receipt
rs '            Some(_) => receipt::moved(&self.db, item),' \
   '            Some(_) => Ok(receipt::moved(&self.db, item)? && item.is_empty()),' \
   a_head_nobody_can_ask_for_is_handed_in_again
# DRK20 the person asks again for what it is not waited for with
ra '    if at.asked || at.works != Works::Tester || stand.why().is_none() {' \
   '    if at.asked || at.works != Works::Tester || (stand.why().is_none() && now.is_empty()) {' \
   a_receipt_lost_twice_is_the_persons_to_ask_for
# DRK21 a tester's cell is put before the work is handed in
ra '        if tested && id.is_some_and(|id| before_done(cells, id)) {' \
   '        if tested && id.is_some_and(|id| before_done(cells, id) && id.is_empty()) {' \
   a_testers_cell_comes_after_the_hand_in
# DRK22 a cell there already is given to the tester
ra '        if checked.worker.is_some() && runs_before_done(db, &b.cell).map_err(read_failed)? {' \
   '        if checked.worker.is_none() && runs_before_done(db, &b.cell).map_err(read_failed)? {' \
   a_testers_cell_comes_after_the_hand_in
# DRK23 a receipt is asked for of a cell nobody but its writer works
ra '    if proof.is_some() && worker.is_none() {' '    if proof.is_none() && worker.is_some() && b.name.is_empty() {' \
   a_testers_cell_comes_after_the_hand_in
# DRK24 a cell asks for a receipt the runner cannot give, in a rulebook edited
ra '        if let Some(w) = body.and_then(|b| receipt_not_had(b.proof.as_deref())) {' \
   '        if let Some(w) = body.and_then(|b| receipt_not_had(b.worker.as_deref())) {' \
   no_cell_asks_for_a_receipt_that_cannot_be_had
# DRK25 ... and one made or edited may ask for it
ra '    if let Some(w) = receipt_not_had(proof.as_deref()) {' \
   '    if let Some(w) = receipt_not_had(worker.as_deref()) {' \
   no_cell_asks_for_a_receipt_that_cannot_be_had
# DRK26 its writer is asked, and the person's fingerprint, for what cannot come
rc '        Stand::Ask | Stand::Full if !can_be_had(proof) => Stand::Person(NOT_HAD.to_owned()),' \
   '        Stand::Full if !can_be_had(proof) => Stand::Person(NOT_HAD.to_owned()),' \
   no_cell_asks_for_a_receipt_that_cannot_be_had
# DRK27 the runner says it gives what its best run does not come to
python3 -I scripts/knife.py crates/aibd/src/receipt_run.rs \
  $'    fn gives(&self, _knives: bool) -> bool {\n        false' \
  $'    fn gives(&self, _knives: bool) -> bool {\n        true' \
  --expect-fail the_best_run_comes_to_what_the_runner_gives \
  -- cargo test -p aibd --locked --lib receipt_runner::tests::
# DRK28 what is red of the machine is said to be the work's
rc '        let says = passed || v.reasons.iter().any(|r| of_the_code(r));' \
   '        let says = passed || v.tests.is_some() || v.reasons.iter().any(|r| of_the_code(r));' \
   only_what_is_red_of_the_code_is_its_fail
# DRK29 a run the list has no more runs for good
rc '    let on = on.into_iter().filter(|r| !there(r));' \
   '    let on = on.into_iter().filter(|r| there(r));' a_run_the_list_has_no_more_is_not_under_way
# DRK30 a word that comes late puts an ended run back under way
python3 -I scripts/knife.py crates/aib-store/src/flow/receipts.rs \
  '            let past = |l: &ReceiptRow| stage(&l.state) > stage(&r.state) && r.at <= l.at;' \
  '            let past = |l: &ReceiptRow| stage(&l.state) > ENDED + stage(&r.state) && r.at <= l.at;' \
  --expect-fail a_word_that_comes_late_changes_nothing \
  -- cargo test -p aib-store --locked --lib flow::receipts::tests::
# DRK31 one refused again for the same reason is not said: nobody is asked, nobody waited for
python3 -I scripts/knife.py crates/aib-store/src/flow/receipts.rs \
  '            let last = last.filter(|l| l.state != REFUSED);' \
  '            let last = last.filter(|l| l.state != AGAIN);' \
  --expect-fail a_word_that_comes_late_changes_nothing \
  -- cargo test -p aib-store --locked --lib flow::receipts::tests::
# DRK32 no page hears that a task waits for the person
rs '        for (item, project) in waited {' \
   '        for (item, project) in waited.into_iter().skip(1) {' \
   a_page_hears_what_became_of_a_receipt
# DRK33 one nobody can give is asked for once more
ra '    if stand.why() == Some(receipt::NOT_HAD) {' \
   '    if stand.why() == Some(receipt::NOT_HAD) && now.is_empty() {' \
   no_cell_asks_for_a_receipt_that_cannot_be_had
# DRK34 (a word changed on the page takes the tester off) is DNT below: the page sends who works it
# DRK35 an AI's proposal does not say who works the cell, nor that it asks for a receipt
python3 -I scripts/knife.py apps/web/dist/dev-flow-custom.js \
   $'    box.appendChild(el(\'p\', \'dfat\', actsOf(words)));\n    whoLines(box, b);' \
   "    box.appendChild(el('p', 'dfat', actsOf(words)));" \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# DRK36 nor does the cell itself
python3 -I scripts/knife.py apps/web/dist/dev-flow-custom.js \
   $'    whoLines(box, b);\n    if (S.editing !== c.id) {' "    if (S.editing !== c.id) {" \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser

# FLOW 2.4.6 (做法 r9 §5, §6): a cell left out, and what came of each own cell
nr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::not_runs::; }
nn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_not_run.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::not_runs::; }
# DNK1 a cell left out is gone into all the same
nr crates/aibd/src/dev_flow_steps.rs '            if left_out.iter().any(|n| n.cell == c.key) {' \
   '            if left_out.iter().any(|n| n.cell == c.key && n.id.is_empty()) {' \
   a_cell_left_out_ahead_is_for_the_next_done_only
# DNK2 what was said ahead of a done is not read when it is handed in
nr crates/aibd/src/dev_flow_steps.rs '            unfiled: true,' '            unfiled: false,' \
   a_cell_left_out_ahead_is_for_the_next_done_only
# DNK3 one held for room goes into a cell left out meanwhile
nr crates/aibd/src/dev_flow_steps.rs \
   '        let left_out = !back && handed && rd(self.left_out(&snap, &item.id, &target))?;' \
   '        let left_out = back && handed && rd(self.left_out(&snap, &item.id, &target))?;' \
   one_held_for_room_goes_past_a_cell_left_out
# DNK4 the task stays in the cell it is let out of
nn '        (here && self.wait.is_none()).then_some(WAIT_NEXT)' \
   '        (here && self.wait.is_some()).then_some(WAIT_NEXT)' a_cell_left_out_lets_the_task_go_on
# DNK5 one in its reviews is taken back to be tested, its reviewers not called again
nn '        if queued.is_none() && kind != CODE && !rb::is_own(kind) {' \
   '        if queued.is_none() && kind != CODE && !rb::is_own(kind) && at.is_none() {' \
   a_cell_left_out_lets_the_task_go_on
# DNK6 one that passed is left out
nn '                if results.any(|r| r.cell == cell && r.came.passed()) {' \
   '                if results.any(|r| r.cell.is_empty() && r.came.passed()) {' a_cell_run_after_all_is_gone_back_to
# DNK7 the page counts one left out as passed
nr crates/aibd/src/dev_flow_cells.rs '        self.passed += usize::from(came.passed());' \
   '        self.passed += usize::from(came.passed() || came == CellCame::NotRun);' \
   a_cell_left_out_lets_the_task_go_on
# DNK8 nor is one that failed and goes on
nr crates/aibd/src/dev_flow_cells.rs '        self.passed += usize::from(came.passed());' \
   '        self.passed += usize::from(came.passed() || came == CellCame::Failed);' \
   one_that_failed_and_goes_on_is_failed
# DNK9 a reviewer is told of no own cell
nr crates/aibd/src/dev_flow_read.rs '        v["own_cells"] = json!(own);' \
   '        v["own_cells"] = json!(own.len());' a_cell_left_out_lets_the_task_go_on
# DNK10 the person is asked to name a tester nobody needs
nr crates/aibd/src/dev_flow_now.rs \
   '            let runs = |key: &&String| left_out.iter().all(|n| n.cell != **key);' \
   '            let runs = |key: &&String| left_out.iter().all(|n| n.cell != **key || n.on);' \
   a_cell_left_out_ahead_is_for_the_next_done_only
# DNK11 a seat's token leaves a cell out
nr crates/aibd/src/dev_flow_custom.rs \
   '        Some(CREATE | EDIT | DECLINE | GUARD_OK | RECEIPT_AGAIN | NOT_RUN | PUT_ASIDE)' \
   '        Some(CREATE | EDIT | DECLINE | GUARD_OK | RECEIPT_AGAIN | PUT_ASIDE)' \
   a_cell_is_left_out_by_the_person_with_why
# DNK12 a cell the writer works, or a review, is left out
nn '    let Some((custom, version)) = cell else {' \
   '    let Some((custom, version)) = cell.or(Some((String::new(), 1))) else {' \
   a_cell_is_left_out_by_the_person_with_why
# DNK13 a word on a done held for room on the disk lets it go with none
nn '        Ok(match (self.handed && !self.held, undo) {' \
   '        Ok(match (self.handed || self.held, undo) {' a_word_on_a_done_held_for_room_moves_nothing
# DNK14 one kept on its way goes past a cell that is run after all
nr crates/aibd/src/dev_flow_steps.rs '        Ok(if before && rb::is_own(&now.kind) {' \
   '        Ok(if before && now.key.is_empty() {' \
   one_held_on_its_way_past_a_cell_run_after_all_goes_into_it
# DNK29 one kept out of its 自查 does
nr crates/aibd/src/dev_flow_steps.rs \
   '        let on = !again && (rb::is_own(&from_kind) || from_kind == REVIEW_SELF);' \
   '        let on = !again && rb::is_own(&from_kind);' \
   one_held_out_of_its_self_check_goes_into_a_cell_run_after_all
# DNK15 the step does not say what it goes past, so nothing is read again where it is written
nr crates/aibd/src/dev_flow_steps.rs '        let over = past.filter(|(_, c)| out(&c.key));' \
   '        let over = past.filter(|(_, c)| out(&c.key) && c.key.is_empty());' \
   one_held_for_room_goes_past_a_cell_left_out
# DNK16 a cell put in by the key of one that was tested is counted as passed
nr crates/aibd/src/dev_flow_cells.rs '            let nothing = c.kind == KIND_CUSTOM || unasked;' \
   '            let nothing = c.kind != KIND_CUSTOM && unasked;' \
   what_came_of_a_cell_is_not_of_the_next_by_its_key
# DNK17 so is the question before a cell that was not run
nr crates/aibd/src/dev_flow_cells.rs \
   '            let unasked = matches!(asks, Some(None | Some(CellCame::NotRun)));' \
   '            let unasked = matches!(asks, Some(None));' \
   a_cell_left_out_at_its_question_keeps_no_yes
# DNK18 a writer before reads the words said of an own cell
nr crates/aibd/src/dev_flow_read.rs '    if role == Reads::Writer && !writes {' \
   '    if role == Reads::Writer && !writes && own.is_empty() {' \
   a_writer_before_reads_no_words_of_an_own_cell
# DNK19 the words of the own cells are as long as they come
python3 -I scripts/knife.py crates/aibd/src/dev_flow_read.rs \
   '        own_words(own, Some(OWN_WORDS));' \
   '        own_words(own, Some(OWN_WORDS * 100));' \
   --expect-fail the_words_of_the_own_cells_are_cut_to_a_size \
   -- cargo test -p aibd --locked --lib dev_flow_read::tests::
# DNK20 the tree says nothing of a task's own cells
nr crates/aibd/src/dev_flow_board.rs '            if !own.is_empty() {' \
   '            if own.len() > rows.len() {' the_tree_and_the_card_say_what_came_of_a_cell
# DNK21 nor the card
nr crates/aibd/src/dev_flow_card.rs \
   '        if let Some(came) = own.iter().find(|o| o["cell"] == c.key) {' \
   '        if let Some(came) = own.iter().find(|o| o["cell"] == c.kind) {' \
   the_tree_and_the_card_say_what_came_of_a_cell
# DNK22 the result of a done before is not said to be tested again
nn '            own.again |= self.db.testers_cell(book, &c.key)?.is_some();' \
   '            own.again &= self.db.testers_cell(book, &c.key)?.is_some();' \
   the_tree_and_the_card_say_what_came_of_a_cell
# ---- the page (dev-flow-came.js; ws-static.test.cjs came_*) ----
nc() { python3 -I scripts/knife.py apps/web/dist/dev-flow-came.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DNK23 the AI's word alone is a green dot
nc "const DOT = { receipt: 'done', said: 'said'," "const DOT = { receipt: 'done', said: 'done',"
# DNK24 what is not known to this page is a green dot
nc "? DOT[c.result] : 'said');" "? DOT[c.result] : 'done');"
# DNK25 the tree not read looks as if every cell passed
nc 'S.bad = !Array.isArray(rows);' 'S.bad = false;'
# DNK26 a task put aside is counted
nc "if (r.state === 'cancelled' || (id && (!at || at.id !== id))) continue;" 'if (id && (!at || at.id !== id)) continue;'
# DNK27 one that failed and goes on does not say the person let it
nc '      if (why) out.push(fill(W.go_on, { why }));' ''
# DNK28 the cells of the project before stay
nc "document.addEventListener('dfw:close', () => put([]));" "document.addEventListener('dfw:close', () => {});"
nt() { python3 -I scripts/knife.py "$1" "$2" "$3" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DNK30 one that was in the cell and has no result is a green dot on the card
nt apps/web/dist/dev-flow-card.js "n && !none && !before ? 'done' : 'idle'" "n && !before ? 'done' : 'idle'"
# DNK31 so is the question before it
nt apps/web/dist/dev-flow-card.js "n && !none && !before ? 'done' : 'idle'" "n && !none ? 'done' : 'idle'"
# DNK32 the tree still to be read looks as if every cell passed
nc 'const no = S.bad || S.wait,' 'const no = S.bad,'
# DNK33 a cell with no result is not said before the person says it is right
nc "if (none && (id || r.state === 'done'))" "if (none && r.state === 'done')"
# DNK34 a cell said not ok is not read again while the task stays where it is
nt apps/web/dist/dev-flow.js "'dev_flow.proposal.estimated', 'dev_flow.cell.reported'," "'dev_flow.proposal.estimated',"
# DNK35 the tree does not name the cells nothing came of
nr crates/aibd/src/dev_flow_not_run.rs \
   '        let left = left.filter(|(key, _)| came.iter().all(|v| v["cell"] != *key));' \
   '        let left = left.filter(|(key, _)| came.iter().any(|v| v["cell"] != *key));' \
   the_tree_and_the_card_say_what_came_of_a_cell
# DNK36 a task under one put aside looks as if it goes on
nt apps/web/dist/dev-flow.js "(it.aside || upAside(it) ? ' skip' : '')" "(it.aside ? ' skip' : '')"
# DNK37 the rules page opens on a kind the project does not use
nt apps/web/dist/dev-flow.js 'RB.first === openId || rbTyped()' 'openId'
# DNK38 a draft row that is not settled looks like the others
nt apps/web/dist/dev-flow-talk.js "if (row.state && row.state !== 'decided')" "if (row.state === 'not_this_version')"
# DNK39 a name the person gave is changed into the page's language
nt apps/web/dist/dev-flow.js "p.uid === 'aib000' && own === 'AIB 夥伴' ? W.def_ai : own" "p.uid === 'aib000' ? W.def_ai : own"
# DNK42 the default name is looked for where /seats does not put it
nt apps/web/dist/dev-flow.js "p.uid === 'aib000' && own" "o.persona_uid === 'aib000' && own"
# ---- one run set aside (dev-flow-aside.js; ws-static.test.cjs aside_*) ----
# DNA1 with no why
nt apps/web/dist/dev-flow-aside.js 'if (!why) { s.msg = W.need; draw(); return; }' ''
# DNA2 on one whose command ran again since
nt apps/web/dist/dev-flow-aside.js 'all.filter((r, i) => !all.slice(i + 1).some((x) => same(x, r))).filter(bad)' 'all.filter(bad)'
# DNA3 more than three are not folded
nt apps/web/dist/dev-flow-aside.js 'if (can.length <= SHOWN) put(box);' 'if (true) put(box);'
# DNA4 pressed again after a lost answer, it is another request
nt apps/web/dist/dev-flow-aside.js 'if (s.sent !== why) {' 'if (why) {'
# DNA5 an older done with no name of its runs says nothing
nt apps/web/dist/dev-flow-aside.js 'if (can.length < last.length)' 'if (can.length > last.length)'
# DNA6 on every done ticket, not the latest only
nt apps/web/dist/dev-flow.js 't === lastDone && window.dfAside ?' "t.kind === 'done' && window.dfAside ?"
# DNK43 another is taken off a task with no word said before
nt apps/web/dist/dev-flow-testers.js '    if (taken.length) box.appendChild(' '    if (!it) box.appendChild('
# DNK44 those it tests already are sent again
nt apps/web/dist/dev-flow-testers.js 'act(tasks.filter((t) => !isBy(t, seat)), ' 'act(tasks, '
# DNK45 a task done by half is said not done
nt apps/web/dist/dev-flow-testers.js '=> (n ? Object' '=> (n < 0 ? Object'
# DNK46 a tester is opened in the team with no word on what that stops
nt apps/web/dist/dev-flow.js "r.role === 'tester' && !r.state" "r.role === 'tester' && r.state"
# DNK47 the tree of the project before is put under this one
nt apps/web/dist/dev-flow.js '      if (openId !== id) return;' ''
# DNK48 one that waits for the person does not say for which task
nt apps/web/dist/dev-flow-seats.js 'one: rank === YOU ? oneOf(r) : null' 'one: null'
# DNK49 two of a kind are named as the first
nt apps/web/dist/dev-flow-shell.js "return same.length === 1 ? String" "return same.length ? String"
# DNK40 one named from the team takes the place of another that tests
nt apps/web/dist/dev-flow-testers.js 'each(tasks.filter((t) => !t.tester || t.tester.gone),' 'each(tasks,'
# DNK41 named elsewhere, the open block still says nobody tests
nt apps/web/dist/dev-flow-testers.js "document.addEventListener('dfw:items', () => { if (S.id && !S.acting) load(); });" ''
# ---- who tests, and a cell not run (dev-flow-testers.js; ws-static.test.cjs testers_*, custom_*) ----
# DNT1 a cell is left out with no reason written
nt apps/web/dist/dev-flow-testers.js 'if (!why) { S.msg = W.why_need; draw(); return; }' ''
# DNT2 pressed again after no answer, the word goes out as another one
nt apps/web/dist/dev-flow-testers.js 'key = S.keys[sig] || newKey();' 'key = newKey();'
# DNT3 some of the tasks not named looks as if all were
nt apps/web/dist/dev-flow-testers.js 'S.msg = !r.bad ? done : ' 'S.msg = r.n ? done : '
# DNT4 a seat that writes or reviews one of them can be chosen
nt apps/web/dist/dev-flow-testers.js 'o.disabled = no || !!s.unheard;' 'o.disabled = !!s.unheard;'
# DNT4b (2.1.5 §3) one whose tests AIB cannot hear can be chosen
nt apps/web/dist/dev-flow-testers.js 'o.disabled = no || !!s.unheard;' 'o.disabled = no;'
# DNT5 what is not read looks as if nothing is tested
nt apps/web/dist/dev-flow-testers.js 'S.bad ? W.e_read : W.reading' 'S.bad ? W.none : W.reading'
# DNT6 the second cell of a task is sent with the step before
nt apps/web/dist/dev-flow-testers.js '      at = obj(arr(r.body.tasks)[0]);' ''
# DNT7 a word is sent for a task that went on while it was written
nt apps/web/dist/dev-flow-testers.js 'if (!c || c.can !== a.can) {' 'if (!c) {'
# DNT8 the tester is dropped when its cell's words are changed
nt apps/web/dist/dev-flow-custom.js "if (v('worker') === 'tester') { out.worker = 'tester'; if" "if (v('worker') === 'tester') { if"
# DNT8b (2.1.5 §3) the tests AIB is to hear are asked for on the page and not sent
nt apps/web/dist/dev-flow-custom.js "if (v('proof') !== 'none') out.proof = v('proof');" ''
# DNT9 what is sent after the look at what it changes is not what is shown
nt apps/web/dist/dev-flow-custom.js "form('dfCuEd_', seen || b, !!seen)" "form('dfCuEd_', b, !!seen)"
# DNT10 a receipt that cannot come is asked for again
nt apps/web/dist/dev-flow-custom.js "if (r.stand !== 'person' || none) return;" "if (r.stand !== 'person') return;"

# ---- who could test (dev_flow_testers.rs) ----
kw() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_testers.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::who_tests::; }
# DWT1 a seat that reviews the task is offered
kw '            if self.db.writes_or_reviews(id, seat)? {' \
   '            if self.db.writer(id)?.as_deref() == Some(seat) {' \
   who_could_test_the_tasks_of_a_small_item
# DWT2 a task put aside is named too
kw '        if !alone && over {' '        if !alone && over && ours != over {' \
   who_could_test_the_tasks_of_a_small_item
# DWT3 a button is there that the word is refused for
kw '            let can = if over || look.goes(&key, left.is_some()).is_err() {' \
   '            let can = if over {' a_button_is_what_the_word_is_taken_as
# DWT4 one that failed is called left out
kw '            let failed = came.any(|r| r.cell == key && r.came == CellCame::Failed);' \
   '            let failed = came.any(|r| r.cell == key && r.came == CellCame::NotRun);' \
   a_button_is_what_the_word_is_taken_as
# DWT5 the tasks a seat is named for are before themselves
kw '            w.1.as_deref() == Some(seat) && !tasks.contains(&w.0.item)' \
   '            w.1.as_deref() == Some(seat) && !w.0.item.is_empty()' what_a_task_waits_for_is_said
# DWT6 nobody is said to wait behind the one that has the place
kw '            Some(seat) if self.db.tester_busy(seat)?.contains(&i.id) => self.behind(seat),' \
   '            Some(seat) if !self.db.tester_busy(seat)?.contains(&i.id) => self.behind(seat),' \
   what_a_task_waits_for_is_said
# DWT7 another project's task is named
kw '        match self.row(id).filter(|i| i.project == self.project) {' \
   '        match self.row(id).filter(|i| i.project != self.project || i.id == id) {' \
   another_projects_task_is_not_named
# DWT8 a seat that can only read is offered
kw '        if meta.and_then(|m| m.mode).as_deref() == Some(READS_ONLY) {' \
   '        if meta.and_then(|m| m.mode).as_deref() == Some(READS_ONLY) && seat.is_empty() {' \
   a_seat_that_could_not_report_is_not_offered
# DWT10 one tester failed it so many times: said as if nobody were named
kw '            Room::TooMany => "too_many",' '            Room::TooMany => "nobody",' \
   a_tester_that_failed_it_so_many_times_is_not_waited_for_in_silence
# DWT11 its turn has come: said as if another task had the place
kw '            Room::Free => "turn",' '            Room::Free => "busy",' \
   a_task_whose_turn_it_is_says_so
# DWT9 so is one put away
kw '        all.retain(|s| s.state != ARCHIVED);' '        all.retain(|s| !s.seat_id.is_empty());' \
   a_seat_that_could_not_report_is_not_offered

# ---- 2.1.5 the template 「AIB 開發」 (dev_flow_template.rs; dev_flow_api/tests/template.rs TPL1-TPL6) ----
kp() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::template::; }
# DTP1 its cells are named and never written
kp crates/aibd/src/dev_flow_api.rs '        rows.extend(made.into_iter().filter_map(|c| c.new.map(Row8::Custom)));' \
   '        rows.extend(made.into_iter().filter_map(|c| c.new.map(Row8::Custom)).take(0));' \
   one_press_adds_the_rulebook_and_its_cells
# DTP2 a cell that is there is made again
kp crates/aibd/src/dev_flow_template.rs 'Some(v) if v.body_json == text => Ok(Made {' \
   'Some(v) if v.body_json == text && v.cell.is_empty() => Ok(Made {' \
   added_again_after_it_was_deleted_the_same_cells_are_used
# DTP3 a cell of other words under its name is used all the same
kp crates/aibd/src/dev_flow_template.rs 'Some(v) if v.body_json == text => Ok(Made {' \
   'Some(v) if v.body_json == text || !v.cell.is_empty() => Ok(Made {' \
   a_name_of_other_words_is_said_and_nothing_is_written
# DTP4 a template and a rulebook to copy: one of the two is dropped in silence
kp crates/aibd/src/dev_flow_api.rs 'Some(lang), None) = (b.template.as_deref(), lang, &b.from) else {' \
   'Some(lang), _) = (b.template.as_deref(), lang, &b.from) else {' \
   only_the_person_adds_one_there_is
# DTP5 its cells are the writer's to work
kp crates/aibd/src/dev_flow_template.rs '        worker: Some(TESTER.to_owned()),' \
   '        worker: Some(TESTER.to_owned()).filter(|_| part.is_empty()),' \
   one_press_adds_the_rulebook_and_its_cells
# DTP6 they stand before the hand in
kp crates/aibd/src/dev_flow_template.rs 'hand.map_or(all.len(), |i| i + 1);' \
   'hand.map_or(all.len(), |i| i);' \
   one_press_adds_the_rulebook_and_its_cells
# DTP7 which cell has the name is not said
nt apps/web/dist/dev-flow.js "r.body.what === 'cell') return" "r.body.what === 'book') return"
# DTP8 the template is offered though it was added
nt apps/web/dist/dev-flow.js "b.copied_from === 'template:aib_dev')" "b.copied_from === 'aib_dev')"
# DNK50 a cell that could not be sent any more is counted as left out
nt apps/web/dist/dev-flow-testers.js '      } else missed = true;' '      }'
# DNK51 a task that is over still says its result is to come
nt apps/web/dist/dev-flow-came.js "over: r.state === 'done' }" "over: false }"
# DCU0 the control: a change to a comment only must leave every custom cell test green (R18)
python3 -I - crates/aibd/src/dev_flow_custom.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The page makes a cell."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DCU0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    runs = [subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib",
                            "dev_flow_custom::tests::"], capture_output=True, text=True)]
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = "".join(p.stdout + p.stderr for p in runs)
ran = sum(1 for ln in out.splitlines()
          if ln.startswith("test dev_flow_custom::tests::") and ln.rstrip().endswith("ok"))
ok = all(p.returncode == 0 for p in runs) and ran >= 18
print(f"KNIFE DCU0 control: {'GREEN' if ok else 'RED'} rcs={[p.returncode for p in runs]} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
