#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.3.1 / 3.3.5 / 3.3.6 (FLOW 乙段 3.3 做法-9ad07 r3 §1, §2, §6, §7, §8; 18992 r2, aeb5c
# r3): the left tree and the board, crates/aibd/src/dev_flow_board.rs; 加一個任務, its acts in
# crates/aibd/src/dev_flow_api.rs and its proposals and estimates at version 12 in
# crates/aib-store/src/flow.rs; the page's left tree, folded view and all-projects tabs in
# apps/web/dist/dev-flow.js and dev-flow.css. Each knife breaks one rule and must turn its own
# test red (scripts/knife.py: BITES only when the named test is among the failed); each still
# builds under RUSTFLAGS=-Dwarnings. Run from the repo root. Picked up by the crate-knives job
# (job rust, the default), as knives-dev-flow-tree-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kb() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_board.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kw() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_waiting.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# ---- 3.3.5 加一個任務 (store, version 12) ----
# DPT1 (§8) an upgrade that fails half way is kept: the file says 12 with half the tables
ks '    migrate(&tx, at)?;' \
   '    let _ = migrate(&tx, at);' \
   an_upgrade_that_fails_half_way_leaves_the_old_version_and_no_new_table
# DPT2 (§6 L5) an estimate of the words before they changed still schedules the task
ks '            let Some(minutes) = shown.filter(|_| now.estimated()).map(|e| e.minutes) else {' \
   '            let Some(minutes) = shown.map(|e| e.minutes) else {' \
   a_proposal_becomes_a_task_only_when_accepted_with_an_estimate_of_its_words
# DPT3 (§6) a seat not named to write the small item estimates its task
ks '            if !seats_in(&tx, &now.parent, Role::Write)?.contains(&e.who) {' \
   '            if false && !seats_in(&tx, &now.parent, Role::Write)?.contains(&e.who) {' \
   a_proposal_becomes_a_task_only_when_accepted_with_an_estimate_of_its_words
# DPT4 (§6) a task is proposed under a small item the person already accepted
ks '    if done_in(c, &parent.id)? {' \
   '    if false && done_in(c, &parent.id)? {' \
   a_task_is_proposed_under_an_open_small_item_only

# ---- 3.3.5 加一個任務 (acts) ----
# DPT5 (§6 L5) 同意 with no estimate goes on to the window instead of 409 not_estimated
ka '        return Some(FlowRefused::NotEstimated);' \
   '        return None;' \
   accepting_without_an_estimate_of_the_words_it_has_now_is_not_estimated
# DPT6 (R29) a key the propose act does not take is dropped, not 400 unknown_field
ka '    let b: ProposeBody = parse(body, PROPOSE_TAKES)?;' \
   '    let b: ProposeBody = parse(&json!({ "type": body["type"], "parent": body["parent"], "proposal": body["proposal"], "rev": body["rev"], "name": body["name"], "how_to_test": body["how_to_test"], "idem_key": body["idem_key"] }), PROPOSE_TAKES)?;' \
   accepting_without_an_estimate_of_the_words_it_has_now_is_not_estimated
# DPT7 (R24) anything but a no from the window schedules the task: no window, a made-up ticket
ka '    if matches!(said, WindowSaid::Approved) {' \
   '    if !matches!(said, WindowSaid::Denied) {' \
   a_task_is_never_accepted_without_the_owners_window

# ---- 3.3.1 the left tree, 3.3.6 the board (reads) ----
# DPT8 (§1) an item put aside is read as running
kb '        let state = if layers.out(item, &aside) {' \
   '        let state = if false && layers.out(item, &aside) {' \
   the_tree_reads_each_item_once_under_its_parent_and_a_cancelled_one_is_not_running
# DPT9 (§1) siblings come out last place first: not the order 5.1.4 reads
kb '        stack.extend(kids(Some(i.id.as_str())).into_iter().rev());' \
   '        stack.extend(kids(Some(i.id.as_str())).into_iter());' \
   the_tree_reads_each_item_once_under_its_parent_and_a_cancelled_one_is_not_running
# DPT10 (§2) 等你 is not first
kb '        TAB_WAITING => 0,' \
   '        TAB_WAITING => 9,' \
   the_board_puts_what_waits_for_the_person_first_and_counts_each_kind
# DPT11 (§7) a kind with no code behind it is a key with 0
kw '    Value::Object(out)' \
   '    out.insert("resource".to_owned(), json!(0)); Value::Object(out)' \
   the_board_puts_what_waits_for_the_person_first_and_counts_each_kind
# DPT12 (§2) a proposal not estimated yet waits for the person's 同意
kw 'q.accepted.is_none() && q.estimated()' 'q.accepted.is_none()' \
   the_board_puts_what_waits_for_the_person_first_and_counts_each_kind
# DPT13 (§2) a project all put aside is not in 取消
kb '    let cancelled = !top.is_empty() && top.iter().all(|r| r.state == STATE_CANCELLED);' \
   '    let cancelled = false;' \
   the_board_puts_what_waits_for_the_person_first_and_counts_each_kind
# DPT14 (§2) a task in lookback waiting for its sibling is counted 等驗收
kw '    let lit = review["lit"] == json!(true);' \
   '    let lit = review["lit"] == json!(true) || !item.id.is_empty();' \
   a_task_waiting_for_its_sibling_is_no_acceptance_for_the_person

# ---- the page (apps/web/test/ws-static.test.cjs, devflow_side_* / devflow_mini_* / devflow_board_*) ----
# WTG: 3.3.5 r3 M2, what waits for the person (crates/aibd/src/dev_flow_waiting.rs)
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::waiting::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::waiting::; }
kz() { python3 -I scripts/knife.py crates/aib-store/src/flow/walked.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
# WLK1 a draft not confirmed is one been through (做法 沒做過的站不標做完 r2)
kz '    EXISTS (SELECT 1 FROM draft_locks WHERE project = ?1),' \
   '    EXISTS (SELECT 1 FROM drafts WHERE project = ?1),' \
   a_station_is_walked_by_what_was_done_there
# WLK2 a talk opened with nothing said is one been through
kz 'EXISTS (SELECT 1 FROM points WHERE project = ?1)' \
   'EXISTS (SELECT 1 FROM project_threads WHERE project = ?1)' \
   a_station_is_walked_by_what_was_done_there
# WLK3 a team an AI proposed is put together, whoever was named before it
kz ' AND r.active = 1 AND r.at >= p.at)' ' AND r.active = 1)' \
   a_team_is_walked_once_somebody_was_named_to_write
# WLK4 a seat named to review makes the team
kz 'AND r.item = i.id AND r.role = ?2 AND r.active = 1 AND' \
   'AND r.item = i.id AND ?2 = ?2 AND r.active = 1 AND' \
   a_team_is_walked_once_somebody_was_named_to_write
# WLK9 the one named is taken off, and the team never was
kz 'r.role = ?2 AND r.active = 1 AND r.at >= p.at)' \
   'r.role = ?2 AND r.active = 1 AND r.at >= p.at AND r.rowid = (SELECT MAX(x.rowid) FROM item_roles x WHERE x.item = r.item AND x.role = r.role AND x.seat = r.seat))' \
   a_team_is_walked_once_somebody_was_named_to_write
# WLK10 named in the plan's own millisecond is before it
kz 'r.at >= p.at' 'r.at > p.at' a_team_is_walked_once_somebody_was_named_to_write
# WLK5 the project's answer says no stations
kb '    v["walked"] = row["walked"].clone();' '' \
   a_station_nobody_was_at_is_not_said_to_be_done
# WTK1 work merged is still asked to be merged
kn '        if self.merged_after(id, &at) || !merge_state(self.db, id, None)?.lit {' \
   '        if at.is_empty() || !merge_state(self.db, id, None)?.lit {' \
   a_passed_task_waits_to_be_accepted_and_merged_until_each_is_done
# WTK2 a task nobody writes is not said
kn '                    if self.db.writer(t)?.is_none() {' \
   '                    if self.db.writer(t)?.is_none() && t.is_empty() {' \
   somebody_to_write_or_review_is_asked_for_where_it_is_waited_for
# WTK3 a task put aside is said though it holds nothing
kn '            if named.iter().any(|w| claims.contains(w)) {' \
   '            if named.iter().any(|w| claims.contains(w) || !w.is_empty()) {' \
   a_task_put_aside_in_hand_is_asked_for_while_it_holds_another
# WTK4 a question of an item put aside waits for the person for good
kw '        if of.is_some_and(|s| s.is_none_or(|s| s == STATE_CANCELLED)) {' \
   '        if of.is_some_and(|s| s.is_none_or(|s| s == STATE_CANCELLED && s.is_empty())) {' \
   what_has_a_row_of_its_own_is_listed_from_that_row
# WTK5 what is not read is 0
python3 -I scripts/knife.py crates/aibd/src/dev_flow_board.rs \
   '        Err(e) => json!({ "unreadable": e.kind }),' '        Err(_) => list_json(&[]),' \
   --expect-fail a_project_not_read_is_said_and_the_others_are_listed \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::waiting::
# WTK6 a disk that is looked at again by itself is the person's
kw 'mark.filter(|m| m.state == MARK_ASKED)' 'mark.filter(|m| m.state == MARK_ASKED || m.need > 0)' \
   what_has_a_row_of_its_own_is_listed_from_that_row
# WTK7 a writer with no copy off a seat's folder is said to be merged by a press
kn '        (Err(not), _) => not == Not::Another,' \
   '        (Err(not), _) => not == Not::Another && by.is_empty(),' \
   work_that_cannot_be_merged_here_is_not_said_to_be_merged
# WTK8 a project all done is under 完成 though something waits
kb '    } else if waiting > 0 {' '    } else if waiting > 0 && !all_done {' \
   a_passed_task_waits_to_be_accepted_and_merged_until_each_is_done
# WTK9 a project not read is lost among the running
python3 -I scripts/knife.py crates/aibd/src/dev_flow_board.rs \
   '    let read = |v: &Value| v.get("unreadable").is_none();' '    let read = |_: &Value| true;' \
   --expect-fail a_project_not_read_comes_right_after_what_waits \
   -- cargo test -p aibd --locked --lib dev_flow_board::tests::
# WTK10 a project with a step taken is opened at its talk
kb '    let at = if [STATION_DEV, STATION_DONE].contains(&now) {' \
   '    let at = if [STATION_DONE].contains(&now) {' \
   a_project_is_opened_where_it_stands
# WTK11 an item made by hand with no draft is opened at an empty talk
kw '        None if items => AT_SPLIT,' '        None if items => AT_TALK,' \
   a_project_is_opened_where_it_stands
# WTK12 a task given to another is said to be put aside
kn '                let why = if aside { Why::Aside } else { Why::TakeOff };' \
   '                let why = if aside { Why::Aside } else { Why::Answer };' \
   a_task_given_to_another_is_asked_for_while_it_holds_its_first
# WTK12a (WTG3a, the long walk's seed 17) a seat held by its task put aside is not told so
kn '        let why = if passed_on { Why::TakeOff } else { Why::Aside };' \
   '        let why = if passed_on { Why::TakeOff } else { Why::Answer };' \
   a_plan_put_aside_holds_the_next_claim_and_its_seat_is_told
# WTK13 needs that go round are not said
kn '                return Ok(vec![(Why::Round, p.item.clone())]);' \
   '                return Ok(Vec::new());' \
   needs_that_can_never_be_met_are_the_persons
# WTK14 a 合回 that is never lit is asked for
kn '        let never = !lit || apart || self.folders.away.contains(&by);' \
   '        let never = apart || self.folders.away.contains(&by);' \
   work_nobody_is_called_to_review_is_not_asked_to_be_merged
# WTK15 what is merged into another folder is not said
kn '                if passed && apart_of(&came_off(&by)?, &came_off(seat)?) {' \
   '                if passed && t.is_empty() && apart_of(&came_off(&by)?, &came_off(seat)?) {' \
   work_merged_into_another_folder_is_listed_as_the_seat_is_told
# WTK16 what a seat is told to wait for is not listed
kn '                    out.push((why, t.clone()));' \
   '                    out.extend((!t.is_empty()).then_some((why, t.clone())).filter(|w| w.0 == Why::Empty));' \
   work_nobody_is_called_to_review_is_not_asked_to_be_merged
# WTK17 a summary waits though the work is begun
kw 'if begun.is_none() && v.goes' \
   'if v.goes' \
   a_summary_waits_until_the_work_is_begun
# WTK18 a draft the work went on without waits for good
kw 'is_some_and(|b| b > at)' \
   'is_some_and(|b| b > at && at.is_empty())' \
   a_draft_waits_until_the_work_goes_on_without_it
# WTK19 a project not begun asks for every writer
kn 'nobodys.filter(|_| begun && !named)' \
   'nobodys.filter(|_| (begun || !named) && !named)' \
   work_nobody_writes_is_asked_for_once_the_project_is_begun
# WTK20 work nobody writes stands still unsaid
kn 'nobodys.filter(|_| begun && !named)' \
   'nobodys.filter(|_| begun && named)' \
   work_nobody_writes_is_asked_for_once_the_project_is_begun
# WTK21 a question of a later kind is said as another thing
kw 'kind.unwrap_or(Why::Later.as_str())' \
   'kind.unwrap_or(AGREE)' \
   what_has_a_row_of_its_own_is_listed_from_that_row
# WTK22 a disk mark of a cell the task left is the person
kw '|s| s.to_cell) == m.from_cell {' \
   '|s| s.to_cell) == m.from_cell || m.need > 0 {' \
   what_has_a_row_of_its_own_is_listed_from_that_row
# WTK23 a proposal waits where the seat worked first
kw 'best.max(Some((going, moved, n)))' \
   'best.max(Some((going, moved.filter(|m| *m > 9999), n)))' \
   a_proposal_of_a_seat_in_two_projects_waits_in_one
# WTK24 the person is not asked at their own review
kn '                    out.insert((Why::of_cell(kind), id.clone()));' \
   '                    out.insert((Why::Empty, id.clone()));' \
   the_persons_own_review_is_listed_when_the_work_is_there
# WTK25 a draft made since the work began is gone at the next step
kw 'db.first_step_at(&p.id)' 'db.last_step_at(&p.id)' \
   a_draft_waits_until_the_work_goes_on_without_it
# WTK26 with no 審成果 nobody is asked to accept the work
kw 'if !lit && !crate::' 'if !lit || !crate::' \
   work_nobody_is_called_to_review_is_not_asked_to_be_merged
# WTK27 it is asked for before the small item is all handed in
kt "spot_of(db, snap, &t)?.kind.as_deref() != Some(LOOKBACK) {" \
   "spot_of(db, snap, &t)?.kind.as_deref() != Some(LOOKBACK) && t == item {" \
   work_nobody_is_called_to_review_is_not_asked_to_be_merged
# WTK28 a cell of a later AIB is said to be the person's to answer
kn 'if crate::dev_flow_steps::known_kind(kind) {' \
   'if crate::dev_flow_steps::known_kind(kind) || !kind.is_empty() {' \
   work_in_a_cell_of_a_later_aib_is_not_accepted_for_it
# WTK29 the 驗收 is taken while a task is in such a cell
ka '|| !crate::dev_flow_steps::known_kind(&kind);' \
   '|| (kind.is_empty() && !crate::dev_flow_steps::known_kind(&kind));' \
   work_in_a_cell_of_a_later_aib_is_not_accepted_for_it
# WTK30 a proposal waits in a project put aside
kw '.out(i, &r.snap.aside) {' '.out(i, &r.snap.aside) && n > 9999 {' \
   a_proposal_of_a_seat_in_two_projects_waits_in_one
# WTK31 work no seat waits for is said to have a 要先有 to take off
kn '{ Why::CannotMerge } else { Why::Merge }' '{ Why::MergeNotHere } else { Why::Merge }' \
   work_that_cannot_be_merged_here_is_not_said_to_be_merged
# WTK32 one that cannot be merged is listed twice
kn '            out.remove(&(Why::CannotMerge, id.clone()));' \
   '            out.remove(&(Why::Later, id.clone()));' \
   work_that_cannot_be_merged_here_is_not_said_to_be_merged

# ---- the six stations (dev-flow-shell.js, ws-static.test.cjs shell_*) ----
kv() { python3 -I scripts/knife.py apps/web/dist/dev-flow-shell.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kq() { python3 -I scripts/knife.py apps/web/dist/dev-flow-split.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SHK8 a question with no item has a button that does nothing
kv 'if (g && (w.item || !g.here))' 'if (g || !w.item)'
# SHK1 what waits for the person stays folded
kv '      if (S.got) openWaits();' '      if (false) openWaits();'
# SHK2 a fold the person closed springs open at every read
kv '!S.shut.includes(sigOf(w))' 'true'
# SHK3 the person is moved to the station of the work
kv 'if (!S.set && !S.picked) S.at' 'if (S.now) S.at'
# SHK4 the dot breathes with nobody at work
kv "(how === 'working' && busy ? ' live' : '')" "(how === 'working' ? ' live' : '')"
# SHK5 what is not read is nothing that waits
kv 'bad = S.asked && !S.got;' 'bad = false;'
# SHK6 the folded rows are read one by one
kv "S.at === 'dev' && !!(S.open.prog || S.open.res)" "S.at === 'dev' || true"
# SHK9 the particles flow with nobody at work
kv 'const busyNow = () => !!S.got && Number(S.got.working) > 0;' 'const busyNow = () => !!S.got;'
# SHK10 the same line starts its particles again at every read
kv 'if (f.sig === sig) return;' 'if (false) return;'
# SHK11 the number stays when nothing waits there any more
kv "b.hidden = !k; put(b, k ? String(k) : '');" "if (k) { b.hidden = false; put(b, String(k)); }"
# SHK12 the particles of the folded tree stop at the larger item
kv '.filter((x) => x.dataset && x.dataset.live).pop();' '.filter((x) => x.dataset && x.dataset.live)[0];'
# SHK13 a line is drawn over the two rows of a narrow page
kv ' && from.offsetTop === to.offsetTop;' ';'
# SHK14 the focus falls back to the top once the block is read and drawn again
kv '{ sums(); land(); }' '{ sums(); }'
# SHK15 the person who went on is pulled back
kv "(ev) => { if (!ev.repeat) S.aim = null; }, { passive" "() => {}, { passive"
# SHK16 「等你」 is said twice in one line
kv "key === 'wait' ? String(n) :" "key === '' ? String(n) :"
# SHK17 拆解 stops at what is waited for, not at the link to take off (aeb5c 83027e205 M1)
kv "off: 'needs' }" "off: 'of' }"
# SHK18 with the row not there the focus is given to any button of the block
kv "if (!row || (at" "if (!row && box.querySelector('button')) box.querySelector('button').focus(); if (!row || (at"
# SHK19 the page is scrolled back at every read (18992 83027e205 N1)
kv 'if (first) {' 'if (true) {'
# SHK20 Enter held down presses what the focus came to (afb95 83027e205 L1)
kv "if (ev.repeat && ev.key === 'Enter'" "if (false && ev.key === 'Enter'"
# SHK21 a key held down is taken for the person going on
kv 'if (!ev.repeat) S.aim = null;' 'S.aim = null;'
# SHK22 the focus is given to the button that moves the item
kv "? can(row, '.g') : null;" "? can(row, '.g') : can(row, 'button');"
# SHK23 the opened card is without 驗收 (3.3.5 r3 M1)
kp "if (free && n) bar.appendChild(btn(W.a_btn" "if (!card && free && n) bar.appendChild(btn(W.a_btn"
# SHK24 an act the page sends has no place named for it (r3b L2)
kp "type: 'dev_flow_coordinators_set'" "type: 'dev_flow_coordinators_setx'"
# SHK25 a question is asked behind the opened card
kp "CARD.from = document.activeElement; askMove(true);" "CARD.from = document.activeElement;"
# SHK26 the rows of the split do not say which link a button takes off
python3 -I scripts/knife.py apps/web/dist/dev-flow-split.js 'off.dataset.of = it.id; off.dataset.needs = n.needs;' '' \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# SHK27 the whole of the card's acts is drawn again when somebody's progress moves (18992 12020eb69 M1)
kp "if (moved && it && ACTS.row" "if (false && it && ACTS.row"
# SHK28 what is half typed is lost when the tree is drawn again
kp "inp.value = TYPED.skip;" "inp.value = '';"
# SHK29 an act that is gone hands the focus to the first one there
kp "if (!to || to.disabled) return" "if (!to || to.disabled) return all()[0].focus(); if (false) return"
# SHK30 a link written on the item above is not found (aeb5c 12020eb69 L1)
kv "const ups = a.off && window.dfUp ? window.dfUp(a.item) : [];" "const ups = [];"
# SHK31 what another page wrote meanwhile is written over without a word (18992 0e43706a7 N1)
kp "if (TYPED.was !== now)" "if (false)"
# SHK32 the question asked for one item is carried into the card of another (afb95 12020eb69 L3)
kp "if (BF.ask && bfItem() !== r.id) bfNo();" ""
# SHK33 the card does not read what its item waits for (aeb5c 12020eb69 L4)
kp "if (o && !list.includes(o)) list.push(o);" ""
# SHK37 of the links only those on the item itself are found (18992 e7391c281 L1)
kv "const ups = a.off && window.dfUp " "const ups = a.off && a.off !== 'needs' && window.dfUp "
# SHK34 what the card puts aside has no way back on the card (afb95 f89aa58c6 M1)
kp "    else if (it.aside) bar.appendChild(btn(W.unskip, " "    else if (false) bar.appendChild(btn(W.unskip, "
# SHK35 the question comes late, into the card of another (afb95 f89aa58c6 L1)
kp "if (PROG.card && PROG.card !== of) return trDraw();" ""
# SHK36 a word half composed is cut by a redraw (afb95 0e43706a7 N1)
kp "if (composing()) { IME.due = true; return; }" ""
# SHK38 a task worked now is stopped without asking (3.3.8)
kp "reason: TYPED.skip.trim() }" "reason: TYPED.skip.trim(), running_ok: true }"
# SHK39 (DSKK7; aeb5c r3 M1) what the flow put aside itself never comes back by its own button
kp "else if (held(it)) bar." "else if (it.aside && it.aside.by_flow) bar."
# SHK40 the question comes late, into the card of another (3.3.8)
kp "if (ui.skip !== it.id || PROG.card !== at || TYPED.turn !== turn) return;" "if (TYPED.turn !== turn) return;"
# SHK41 under an item put aside: 先不做, 組隊 and 驗收 are still there (3.3.8)
kp "const free = !it.aside && !upAside(it);" "const free = !it.aside;"
# SHK42 the breakdown's list gives what the flow put aside a button that does nothing (3.3.8)
python3 -I scripts/knife.py apps/web/dist/dev-flow-split.js \
   "if (d.who === S.got.by_flow && held(it.id)) {" "if (d.who === S.got.by_flow && false) {" \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# SHK43 the yes does not say what the question named (3.3.9)
kp ", running_seen: runSeen(asked) }" " }"
# SHK44 another one began: the page says yes again by itself (3.3.9)
kp "body: asked ? asked.body : body }; drawTree();" "body: asked ? asked.body : body }; drawTree(); if (asked) skipSend(it, ui.skipAsk);"
# SHK45 a second press at once says yes to a question nobody read (3.3.9, 18992 r1 L1)
kp "if (left > 0) { go.disabled = true;" "if (false) { go.disabled = true;"
# SHK46 the focus is not put on what is asked, nor kept where it was (3.3.9, 18992 r1 L1)
kp "if (at) (at.disabled ? all[0] : at).focus();" ""
# SHK47 the one it did not ask about is not marked (3.3.9, 18992 r1 L2)
kp "if (x.new === true) p.appendChild(" "if (false) p.appendChild("
# SHK48 a late answer brings back the question the person cancelled (3.3.9, aeb5c r1 L5)
kp " || TYPED.turn !== turn) return;" ") return;"
# SHK49 the breakdown's yes goes to the tree as it is now, not as it was asked (3.3.9, afb95 r1 L2)
kq "Object.assign({}, first, { running_ok: true," "Object.assign({}, first, { tree_rev: S.got.tree_rev, running_ok: true,"
# SHK50 the breakdown brings back the question the person cancelled (3.3.9, afb95 r1 L2)
kq "    if (S.ask !== mine) return;" "    if (false) return;"
# SHK52 the tree moved: the breakdown's question stays with the old one (afb95 on 689b71537 L2)
kq "    if (!r && asked && !S.pending) {" "    if (false) {"
# SHK53 a reason half typed is lost when somebody else's work draws the tree again (18992 on 55e755936 N1)
kq "inp.addEventListener('input', () => { ask.why = inp.value; });" ""
# SHK54 the card's buttons move away under the hand when its content is read (001c4's walk of 55e755936)
python3 -I scripts/knife.py apps/web/dist/dev-flow.css "place-items:start center;padding-top:6vh" "place-items:center" \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# SHK55 the breakdown's list stays as it was when the tree changes elsewhere (the same walk)
kq "if (!S.busy && (!S.got || S.got.tree_rev < S.rev)) load();" ""
# SHK56 what changes while it is read is missed
kq "if (S.got.tree_rev < S.rev && S.chased !== S.rev) { S.chased = S.rev; S.again = true; }" ""
# SHK57 the tree stays as it was when the breakdown's list changes it
kp "document.addEventListener('dfw:did', () => { if (openId) loadTree(); });" ""
# SHK58 it reads for another project's rev (afb95 on 0f6ba4991 L1)
kq "if (!S.id || d.project !== S.id) return;" "if (!S.id) return;"
# WLK6 every station before the one it is at is done again
kv "? (been ? 'done' : 'idle')" "? 'done'"
# WLK7 the same on the board
kp "? (been(s) ? 'done' : 'idle')" "? 'done'"
# WLK8 the stations been through are lost with a kind that is not read
kv "if (b) S.walked = arr(b.walked);" "if (S.got) S.walked = arr(b.walked);"
# SHK64 a rev it never reaches is read for without end (18992 on 815c4c90a N1)
kq "if (S.got.tree_rev < S.rev && S.chased !== S.rev) {" "if (S.got.tree_rev < S.rev) {"
# SHK65 a project left while it is read, and not read: the words stand on the next one (18992 on 815c4c90a N2)
kq "      if (of !== S.id) return; // 讀的時候換了專案" "      // 讀的時候換了專案"
# SHK59 and the tree of another project is drawn under this one's name
kp "      if (of !== openId) return;" ""
# SHK60 a row once moved takes the focus at every redraw (afb95 on 0f6ba4991 L2)
kq "    S.focus = ''; // 搬過" "    // 搬過"
# SHK61 it is taken from the card
kq "const at = goes && (loose || mine) ? goes : id;" "const at = goes || id;"
# SHK62 the cursor leaves the reason when the list is drawn again
kq "if (to && caret) to.setSelectionRange(caret[0], caret[1]);" ""
# SHK63 a word half composed is cut by a redraw
kq "    if (composing()) { S.due = true; return; }" ""
# SHK51 the breakdown says a number again, not the cell's name (3.3.9, afb95 on 3.3.8 N3)
kq "它正在做「{cell}」這一格" "它正在做第 {n} 格({cell})"
# SHK7 an id twice on the page
python3 -I scripts/knife.py apps/web/dist/dev-flow.html 'id="dfBackHead"' 'id="dfRbHead"' \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser

# DPT15 the tab's count is every row, not the rows the tab shows
kp "const n = rows.filter((r) => r.state === tab).length;" "const n = rows.length;"
# DTL1 a task has a dot of its own in the folded view
kp "|| r.layer === 'task' || r.layer === 'subtask') continue;" ") continue;"
# DTL2 the dot of half-done work looks like one not begun
kp "(half ? ' half' : '')" "''"
# DTL3 a small item whose task is worked on is nobody's
kp ".flatMap((r) => upOf(r.id))" ".map((r) => r.id)"
# DTL4 the number on a ring counts every row
kp "(y.parent || '') === up).findIndex" "true).findIndex"
# DPT16 the folded view draws a dot for a row put aside
kp "if (r.state === 'cancelled' || r.layer" "if (r.layer"
# DPT17 Tab to a dot shows no name or progress
kp "d.addEventListener('focus', () => popShow(r, d));" ""
# DPT18 Esc leaves the popover up
kp "else if (SIDE.pop) popHide();" ""
# DPT19 a row clicked asks for no card
kp "document.dispatchEvent(new CustomEvent('dfw:card', { detail: { id: r.id, project: openId, help: HELP } }));" ""
# DPT20 what is kept in localStorage holds the items' names
kp "open: Object.keys(SIDE.open).filter((k) => SIDE.open[k]).slice(0, 500)" \
   "open: sideRows().map((r) => r.id + ' ' + r.name)"
# DPT21 (R24) a no from the window sends 同意 again with the ticket
kp "if (said !== 'approved') { delete ADD.keys[keyOf];" "if (false) { delete ADD.keys[keyOf];"
# DPT22 同意 is offered before the AI estimated
kp "if (q.estimated && !q.item) {" "if (!q.item) {"
# DPT23 the board's tab count is every project
kp "const n = all.filter((p) => p.tab === tab).length;" "const n = all.length;"
# DPT24 the board is read again on events while a project is open
kp "const boardEvent = (blk) => !openId && " "const boardEvent = (blk) => "
# DPT25 the folded view is not 40px
python3 -I scripts/knife.py apps/web/dist/dev-flow.css \
   '.dfside.fold{width:40px}' \
   '.dfside.fold{width:48px}' \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser

# ---- afb95 3.3 r1 L1, N2: 同意 is for what the window showed ----
# DPT26 (L1) the window's params leave out the estimate and its minutes: another estimate after
# the window, the same minutes, is taken as approved
ka '        params: serde_json::to_vec(&p).unwrap_or_default(),' \
   '        params: serde_json::to_vec(&json!({ "proposal": p["proposal"], "rev": p["rev"] })).unwrap_or_default(),' \
   an_accept_after_the_estimate_or_the_words_changed_is_content_changed
# DPT27 (L1) the store takes the latest estimate, not the one the window showed
ks '            let shown = now.estimate.as_ref().filter(|e| e.id == a.estimate);' \
   '            let shown = now.estimate.as_ref().filter(|_| true);' \
   an_accept_takes_only_the_latest_estimate_of_a_seat_still_writing
# DPT28 (N2) an estimate of a seat taken off writing the small item still counts
ks '            let shown = shown.filter(|e| writes.contains(&e.who));' \
   '            let shown = shown.filter(|_| true || writes.is_empty());' \
   an_accept_takes_only_the_latest_estimate_of_a_seat_still_writing

# ---- 18992 3.3 r1 L1, L2: the page hears an estimate; no undecided count from 等你 ----
# DPT29 (L1) an estimate writes no event: 同意 stays grey on the page until another read
ka '        estimated_told(&db, cx.store, e);' \
   '        let _ = (e, estimated_told);' \
   a_proposal_and_its_estimate_each_tell_the_page_with_ids_only
# DPT30 (L1) the page does not read the tree again when its project's estimate comes
kp "          if (sideEvent(blk)) pokeSide();" ""
# DPT31 (L2) 還有 N 件沒定 written from the 等你 count again
kp "fill(W.b_stop, { st: stop }))); // 18992 r1 L2" \
   "fill(W.b_stop, { st: stop }) + (n ? '還有 ' + n + ' 件沒定' : ''))); // 18992 r1 L2"

# ---- afb95 2.2 L1, at the 2.2 and 3.3 merge: a 你審 cell's 對 is not the 驗收 ----
# DPT32 (L1) the store reads a 你審 cell's 對 as the 驗收: the task done, its small item closed
python3 -I scripts/knife.py crates/aib-store/src/flow.rs \
   '               AND CASE WHEN json_valid(body) THEN json_type(body, ?4) END IS NULL' \
   '               AND CASE WHEN json_valid(body) THEN json_type(body, ?4) END IS NOT ?3' \
   --expect-fail a_person_cells_ok_is_not_the_acceptance_on_the_tree_or_the_board \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DPT33 (L1) the board reads a 你審 cell's 對 as the 驗收: 等驗收 does not count the task
kw '    let accepting = |t: &TicketRow| t.kind == verdict && !names_cell(&t.body);' \
   '    let accepting = |t: &TicketRow| t.kind == verdict && (names_cell(&t.body) || true);' \
   a_person_cells_ok_is_not_the_acceptance_on_the_tree_or_the_board

# DPT34 the tree names a cell by its key alone: the person's own cell is 「another step」
kp 'li.appendChild(el('\''span'\'', '\''dfat'\'', HELP.cell(r.at)));' \
   'li.appendChild(el('\''span'\'', '\''dfat'\'', cellWord(r.at.cell)));'
# DPT35 the cells' names that come late are not filled in on the tree
kp 'sideRows().map((r) => (r.at ? HELP.cell(r.at) : '\'''\''))]);' \
   '0]);'

# DPT0 the control: a change to a comment only must leave every test these knives use green (R18)
python3 -I - crates/aibd/src/dev_flow_board.rs crates/aib-store/src/flow.rs apps/web/dist/dev-flow.js <<'PY'
import subprocess, sys
board, store, page = sys.argv[1], sys.argv[2], sys.argv[3]
marks = [(board, "/// Whether `item` sits somewhere under `top`."),
         (store, "/// A project's proposals at their latest revs, in the order first proposed."),
         (page, "  // 收起來的小樹:一圈(專案完成度)+ 一列一點")]
origs = {}
for f, old in marks:
    origs[f] = open(f, encoding="utf-8").read()
    if origs[f].count(old) != 1:
        print("KNIFE DPT0 control: pattern not found once; nothing changed"); sys.exit(2)
runs = [(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::"],
         "test dev_flow_api::tests::", 40),
        (["cargo", "test", "-p", "aib-store", "--locked", "--lib", "flow::tests::"],
         "test flow::tests::", 40),
        (["cargo", "test", "-p", "aibd", "--locked", "--test", "page_static",
          "the_page_is_checked_without_a_browser"],
         "test the_page_is_checked_without_a_browser", 1)]
ok = True
try:
    for f, old in marks:
        open(f, "w", encoding="utf-8").write(origs[f].replace(old, old + " (control)", 1))
    for cmd, prefix, least in runs:
        p = subprocess.run(cmd, capture_output=True, text=True)
        out = p.stdout + p.stderr
        ran = sum(1 for ln in out.splitlines() if ln.startswith(prefix) and ln.rstrip().endswith("ok"))
        good = p.returncode == 0 and ran >= least
        print(f"KNIFE DPT0 control {' '.join(cmd[3:])}: {'GREEN' if good else 'RED'} rc={p.returncode} ran_ok={ran}")
        ok = ok and good
finally:
    for f, _ in marks:
        open(f, "w", encoding="utf-8").write(origs[f])
sys.exit(0 if ok else 1)
PY
