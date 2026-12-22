#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 5.1.1-5.1.3, a confirmed draft broken down into four layers, its order and 先不做
# (乙段 5.1 做法 r3; aeb5c r1/r2, 18992 r1): crates/aibd/src/dev_flow_split.rs, the rules of
# crates/aib-store/src/flow.rs it answers with (dev-flow.sqlite version 13) and the page
# apps/web/dist/dev-flow-split.js. Each knife breaks one protection and must turn its own test red
# (scripts/knife.py: BITES only when the named test is among the failed); the DSP number in a
# test's comment is the test's. Run from the repo root. Picked up by the crate-knives job (job
# rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kp() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_split.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }
kf() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_split::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }

# DSP1 (DSP4, aeb5c r1 M2 / r2 knife) a draft row neither broken down nor skipped is taken
kp '    if !dropped.is_empty() {' \
   '    if false && !dropped.is_empty() {' \
   a_row_neither_broken_down_nor_skipped_is_refused
# DSP2 (DSP3, 18992 r1 N1) any member of the thread hands in the breakdown, not the breaker only
kp '    if breaker.seat != who || !breaker.member {' \
   '    if !breaker.member {' \
   only_the_breaker_hands_in_the_breakdown
# DSP3 (DSP2, R33) a minor item names a row only an older draft version had
kp '    if it.from_rows.iter().any(|r| !rows.contains(r)) {' \
   '    if false && it.from_rows.iter().any(|r| !rows.contains(r)) {' \
   a_minor_item_names_rows_of_this_draft_version
# DSP4 (DSP2, 第 6 節小項目第 1 條) a minor item names no row of the draft
kp '    if level == LEVEL_MINOR && it.from_rows.is_empty() {' \
   '    if false && level == LEVEL_MINOR && it.from_rows.is_empty() {' \
   a_minor_item_names_rows_of_this_draft_version
# DSP5 (DSP5, 18992 r1 L2) 501 items are taken
kp '    if items.is_empty() || items.len() > ITEMS_MAX {' \
   '    if items.is_empty() {' \
   a_breakdown_past_its_limits_is_refused_and_nothing_is_written
# DSP6 (DSP6, r3) needs that go round are taken
kp '    if let Some(round) = needs_round(&tree, &edges) {' \
   '    if let Some(round) = needs_round(&tree, &edges).filter(|_| false) {' \
   needs_are_keys_of_the_tree_and_never_a_round
# DSP7 (DSP6, r3) an item needs its own parent
kp '            if up.contains(n) || above(items, at, n).iter().any(|a| a == k) {' \
   '            if false && (up.contains(n) || above(items, at, n).iter().any(|a| a == k)) {' \
   needs_are_keys_of_the_tree_and_never_a_round
# DSP8 (DSP1, 第 6 節小項目第 4 條) four lines of 怎麼試 are not marked 太大
kp '                too_big: it.how_to_test.len() > TOO_BIG_LINES,' \
   '                too_big: it.how_to_test.len() > TOO_BIG_LINES + 1,' \
   a_breakdown_from_the_breaker_is_four_layers_and_reads_again
# DSP9 (DSP1, 第 5 條) shared_base does not go first among its siblings, no order_hint
kp '        list.sort_by_key(|i| !items[*i].shared_base);' \
   '        list.sort_by_key(|i| items[*i].shared_base && false);' \
   a_breakdown_from_the_breaker_is_four_layers_and_reads_again
# DSP10 (DSP1, 18992 r1 L2) a breakdown writes no event
kp '        journal_new(&db, cx.store, FlowTable::Breakdowns, &row.id);' \
   '        let _ = (&db, cx.store, &row.id, journal_new, FlowTable::Breakdowns);' \
   a_breakdown_from_the_breaker_is_four_layers_and_reads_again
# DSP11 (DSP1) the breaker's token hands in nothing (the act is the page's)
kp '        SplitAct::Submit => SplitWho::Breaker,' \
   '        SplitAct::Submit => SplitWho::PageOnly,' \
   a_breakdown_from_the_breaker_is_four_layers_and_reads_again
# DSP12 (DSP3, 18992 r1 N1) the page names a breaker who is not in the thread
kp '    if !cx.member_now(&talk.thread_id, &breaker) {' \
   '    if false && !cx.member_now(&talk.thread_id, &breaker) {' \
   only_the_breaker_hands_in_the_breakdown
# DSP13 (DSP8, R24) 確認怎麼試 locks without the owner's window
kp '    if said != WindowSaid::Approved {' \
   '    if false && said != WindowSaid::Approved {' \
   a_confirmed_how_to_test_is_not_the_ais_to_change
# DSP14 (DSP13, aeb5c r1 M1) a task worked now is put aside with no confirm naming its cell
kp '    if !running.is_empty() && !b.running_ok {' \
   '    if false && !running.is_empty() && !b.running_ok {' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP15 (DSP13, 18992 r1 L3) the 先不做 leaves the task's span running (waits for the AI)
kp '            .map(|p| p.close.clone())' \
   '            .map(|p| { let _ = p; Vec::new() })' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP16 (DSP13, aeb5c r1 M1) the 請停 does not say the cell
kp '                text: stop_words(&r.item, cell),' \
   '                text: cell.chars().take(0).collect(),' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP17 (DSP13, aeb5c r1 M1) 加回來 does not open the cell it was in again
kp '    if last.end_at.is_none() || last.result.as_deref() != Some(INTERRUPTED) {' \
   '    if true || last.end_at.is_none() || last.result.as_deref() != Some(INTERRUPTED) {' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP18 (DSP13, 18992 r1 L3) a ticket on a task put aside is filed
kf '            if let Some(r) = split_bar_in(&tx, &item, t.kind)? {' \
   '            if let Some(r) = split_bar_in(&tx, &item, t.kind)?.filter(|_| false) {' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP19 (DSP13) a held step moves a task put aside
kf '            if aside_in(&tx, &w.step.item)? {' \
   '            if aside_in(&tx, &w.step.item)? && false {' \
   a_task_worked_now_is_stopped_and_comes_back_to_its_cell
# DSP20 (DSP7, 18992 r1 L1 knife) the tree reads every item of the project, both versions
kf '    let latest = latest_split_in(c, project)?.map(|v| v.to_string());' \
   '    let latest = latest_split_in(c, project)?.map(|v| v.to_string()).filter(|_| false);' \
   the_tree_now_is_the_latest_breakdown_and_a_claim_closes_it
# DSP21 (DSP9, 5.1.2) a broken-down item moves under another parent
kf '                if m.parent != item.parent {' \
   '                if false && m.parent != item.parent {' \
   a_broken_down_item_moves_among_its_siblings_only
# DSP22 (DSP12, aeb5c r1 L1 / r2 knife) the flow's own 先不做 is not counted: the last major goes
kf '    if split && majors_left(now, aside) > 0 && majors_left(now, &out) == 0 {' \
   '    if split && majors_left(now, aside) > 0 && majors_left(now, &[aside, &[item.to_owned()][..]].concat()) == 0 {' \
   the_last_major_stays_even_through_the_flows_own
# DSP23 (DSP11, aeb5c r1 M3 / r2 N1 knife) a task brought back leaves the minor the flow put aside
kf '                    back.push(was);' \
   '                    back.truncate(1); let _ = was;' \
   a_task_brought_back_brings_back_the_minor_the_flow_put_aside
# DSP24 (DSP10, 第 6 節) a child comes back under a parent the person put aside
kf '                    if was.who != BY_FLOW {' \
   '                    if false && was.who != BY_FLOW {' \
   a_deferred_major_takes_all_under_it_and_comes_back_to_its_place
# DSP25 (DSP8, 第 2 條) a breakdown changes a 怎麼試 the person confirmed
kf '                    if test_lines(&text) != test_lines(&it.how_to_test) {' \
   '                    if false && test_lines(&text) != test_lines(&it.how_to_test) {' \
   a_confirmed_how_to_test_is_not_the_ais_to_change
# DSP26 (DSP7) 重拆 is taken after a task was claimed
kf '            if started_in(&tx, &b.project)? {' \
   '            if started_in(&tx, &b.project)? && false {' \
   the_tree_now_is_the_latest_breakdown_and_a_claim_closes_it
# DSP27 (DSS1) a version 10 file is not brought to the split version
ks '    if from < V_SPLIT {' \
   '    if from < V_SPLIT && false {' \
   a_version_10_file_comes_to_the_split_version_with_every_table
# DSP28 (DSP17, R2 R15) the breakdown page reads on a timer
python3 -I scripts/knife.py apps/web/dist/dev-flow-split.js \
   "  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   "  setInterval(load, 5000); document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   --expect-fail the_page_shows_the_breakdown_from_the_route_and_its_events \
   -- cargo test -p aibd --locked --lib dev_flow_split::tests::
# DSP29 (DSP17, R22) a word of the page is not the glossary's
python3 -I scripts/knife.py apps/web/dist/dev-flow-split.js \
   'e_reason: "이유는 200자까지입니다."' \
   'e_reason: "이유는 200자까지."' \
   --expect-fail the_page_shows_the_breakdown_from_the_route_and_its_events \
   -- cargo test -p aibd --locked --lib dev_flow_split::tests::

# DSP30 (DSP18, afb95 REVIEW ef01b0ff7 L1) the write takes a breaker named since aibd checked
kf '            if row_now != b.breaker_row || seat.as_deref() != Some(b.who.as_str()) {' \
   '            if false && (row_now != b.breaker_row || seat.as_deref() != Some(b.who.as_str())) {' \
   a_breakdown_checked_before_a_new_breaker_or_draft_is_not_written
# DSP31 (DSP18, afb95 L1) the write takes a draft that is no longer the latest confirmed one
kf '            if last_version_in(&tx, &b.project)? != b.draft_version || !confirmed {' \
   '            if false && (last_version_in(&tx, &b.project)? != b.draft_version || !confirmed) {' \
   a_breakdown_checked_before_a_new_breaker_or_draft_is_not_written
# DSP32 (DSP19, afb95 L2) a breaker gone from the thread hands in the breakdown
kp '    if breaker.seat != who || !breaker.member {' \
   '    if breaker.seat != who {' \
   a_breaker_out_of_the_thread_hands_in_nothing
# DSP33 (DSP20, afb95 L3) a seat's token names itself the breaker: both doors at once, the who_may
# refusal seat_answer asks first and the page_only arm, in one anchor (they stand together)
kp $'    if let Some(r) = seat_refusal(body) {\n        return Err(r);\n    }\n    match SplitAct::of(body) {\n        Some(SplitAct::Submit) => submit_answer(cx, seat, body, fresh),\n        Some(SplitAct::Read) => tree_read_answer(cx, seat, body),\n        Some(_) => Err(page_only()),' \
   $'    match SplitAct::of(body) {\n        Some(SplitAct::Submit) => submit_answer(cx, seat, body, fresh),\n        Some(SplitAct::Read) => tree_read_answer(cx, seat, body),\n        Some(SplitAct::BreakerSet) => breaker_answer(cx, seat, body, fresh),\n        Some(_) => Err(page_only()),' \
   a_seat_token_sends_none_of_the_pages_acts
# DSP34 (DSP21, afb95 N1) an older breakdown's minor item opens the owner's window
kp '    if !in_tree {' \
   '    if false && !in_tree {' \
   an_older_trees_minor_asks_no_window
# DSP35 (DSP22, 18992 REVIEW 5.1 碼 M1) 加回來 of a major opens only the major, not its tasks
kp '        for id in under(&tree, &r.item) {' \
   '        for id in [r.item.clone()] {' \
   a_major_brought_back_brings_its_stopped_tasks_back_to_their_cells
# DSP36 (DSP23, 18992 REVIEW 5.1 碼 L1) a span opened since the read runs on under a 先不做
kf '            if open_unplanned_in(&tx, &d.runs, &d.close)? {' \
   '            if open_unplanned_in(&tx, &d.runs, &d.close)? && false {' \
   a_span_opened_after_the_read_stops_the_defer
# DSP37 (DSP7, 18992 N1) an older breakdown's item is moved
kf '                if !now.iter().any(|i| i.id == item.id) {' \
   '                if false && !now.iter().any(|i| i.id == item.id) {' \
   the_tree_now_is_the_latest_breakdown_and_a_claim_closes_it
# DSP38 (DSP8, 18992 N2) a lock of a 怎麼試 changed on the page since still binds a breakdown
kf '    Ok(got.and_then(|(text, sha)| (hash(&text) == sha).then_some(text)))' \
   '    Ok(got.and_then(|(text, sha)| (hash(&text) == sha || true).then_some(text)))' \
   a_confirmed_how_to_test_is_not_the_ais_to_change
# DSP39 (DSP6, 18992 刀) the page's 要先有 goes round (set_prereq's own check)
kf '                if let Some(round) = needs_round(&tree, &edges) {' \
   '                if let Some(round) = needs_round(&tree, &edges).filter(|_| false) {' \
   needs_are_keys_of_the_tree_and_never_a_round
# DSP40 (afb95 N2) a pairing carried over an update sends the breakdown's acts
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
   '            let split_page_elsewhere = held_as_user_page(&page).await || page.carried;' \
   '            let split_page_elsewhere = held_as_user_page(&page).await;' \
   --expect-fail the_breakdown_acts_answer_the_built_in_page_in_this_pairing_only \
   -- cargo test -p aibd --locked --lib seat_input::tests::
# DSP41 (DSP17, 18992 L2) 重拆 is sent at once, without the row of what it clears
python3 -I scripts/knife.py apps/web/dist/dev-flow-split.js \
   '    S.againAsk = true; draw();' \
   "    send({ type: 'dev_flow_breakdown_ask', project: S.id }, () => say(W.asked, true));" \
   --expect-fail the_page_shows_the_breakdown_from_the_route_and_its_events \
   -- cargo test -p aibd --locked --lib dev_flow_split::tests::
# DSP42 (DSP42, 18992 r1 L3) a 先不做 writes no release: its tasks keep their queue places
kf '            for q in release(&queue_rows_in(&tx)?) {' \
   '            for q in release(&queue_rows_in(&tx)?).into_iter().filter(|_| false) {' \
   a_deferred_task_lets_its_queue_place_go
# DSP43 (DSP42, 18992 r1 L3) only a turn held goes: a seat waiting for a task put aside stays
python3 -I scripts/knife.py crates/aibd/src/dev_flow_queue.rs \
   '    for p in q.places.iter().filter(|p| tasks.contains(&p.task)) {' \
   '    for p in q.places.iter().filter(|p| tasks.contains(&p.task) && p.turn) {' \
   --expect-fail a_deferred_task_lets_its_queue_place_go \
   -- cargo test -p aibd --locked --lib dev_flow_split::tests::
# DSP44 (DSP42, 18992 r1 L3) the tasks under the item are not the ones whose places go
kp '        .filter_map(|r| r.strip_prefix(crate::dev_flow_api::RUN_PREFIX))' \
   '        .filter_map(|r| r.strip_prefix("no_run:"))' \
   a_deferred_task_lets_its_queue_place_go

# DSP0 the control: a change to a comment only must leave every test these knives use green
# (R18): the 24 of dev_flow_split, seat_input's and the store's flow tests. Plain bash, no
# Python of its own (18992 REVIEW 5.1 碼 N4); the file is written back, never copied back (a
# new mtime, as knife.py does).
# DSKK1 (3.3.8) 先不做 writes `skip_at` as well, as the older act did
kf '            // 18992 r1 L3: its queue places go with the spans, read and written in this one' \
   '            tx.execute("UPDATE items SET skip_at = ?2 WHERE id = ?1", params![d.item, key.at])?;' \
   an_older_pages_act_is_the_same_put_aside
# DSKK2 (3.3.8) the older act stops a task worked now without asking
kp '        running_ok: false,' \
   '        running_ok: true,' \
   an_older_pages_act_is_the_same_put_aside
# DSKK3 (3.3.8; 18992 on its 做法 L1) the item's own rev is not checked in the write
kf '                DeferAt::Item(r) if r != item.rev => Some(FlowRefused::Stale(item.rev)),' \
   '                DeferAt::Item(r) if r < 0 => Some(FlowRefused::Stale(item.rev)),' \
   an_older_pages_act_is_the_same_put_aside
# DSKK4 (3.3.8) what was put aside by the older way is not counted
kf '                if i.skip_at.is_some() || deferred_in(&tx, &i.id)?.is_some() {' \
   '                if deferred_in(&tx, &i.id)?.is_some() {' \
   what_was_put_aside_the_older_way_counts
# DSKK8 (3.3.9, afb95 on 3.3.8 N2) a task the question did not name is stopped without asking
kp '    if named.is_some_and(|n| not_named(&running, n, &mut shown)) {' \
   '    if named.is_some_and(|n| not_named(&running, n, &mut shown) && false) {' \
   a_seat_the_question_did_not_name_is_asked_about
# DSKK9 (3.3.9, aeb5c r1 L5) the question's seat is not held against who works it now
kp '        if !named.contains(&(r.item.as_str(), r.who.as_str(), r.cell.as_str())) {' \
   '        if !named.iter().any(|n| (n.0, n.2) == (r.item.as_str(), r.cell.as_str())) {' \
   another_cell_or_another_seat_is_asked_about_again
# DSKK10 (3.3.9) nor its cell
kp '        if !named.contains(&(r.item.as_str(), r.who.as_str(), r.cell.as_str())) {' \
   '        if !named.iter().any(|n| (n.0, n.1) == (r.item.as_str(), r.who.as_str())) {' \
   another_cell_or_another_seat_is_asked_about_again
# DSKK11 (3.3.9, afb95 做法 r1 M1) what ends is found by the task again, not by the spans checked
kp '        let spans: Vec<String> = running.iter().map(|r| r.span.clone()).collect();' \
   '        let spans = db.open_spans().map_err(read_failed)?.into_iter().filter(|s| runs.contains(&s.run)).map(|s| s.id).collect::<Vec<String>>();' \
   a_seat_that_took_over_after_the_check_is_not_stopped
# DSKK12 (3.3.9, afb95 r3 N1) one that ended by itself is told to stop
kp '        .filter(|(r, _)| ends(r))' \
   '        .filter(|(r, _)| ends(r) || !r.span.is_empty())' \
   a_seat_done_after_the_check_is_not_told_to_stop
# DSKK13 (3.3.9, aeb5c r1 L4) the 請停 does not say the person's own name of the cell
kp '    if let Some(own) = v["name"].as_str() {' \
   '    if let Some(own) = v["name"].as_str().filter(|_| false) {' \
   the_stop_says_the_cells_name
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_split.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::aside::; }
# DSKK14 (DSK20, 001c4's walk of 55e755936) a tree by hand named by its level: its small item is 總綱
ka '    if let Some(l) = layers.layer(it) {' \
   '    if let Some(l) = layers.layer(it).and(aib_store::flow::layers::Layer::of(it.level, true)) {' \
   a_tree_by_hand_has_its_own_layers_and_its_tasks_count
# DSKK15 (DSK20) its tasks are not counted
ka '    for it in layers.tasks() {' \
   '    for it in v.items.iter().filter(|i| i.level == LEVEL_TASK) {' \
   a_tree_by_hand_has_its_own_layers_and_its_tasks_count
# DSKK16 (DSK21, the long walk's seed 13) a 不對 is taken on a task put aside
kz() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::aside::; }
kz '            let put_aside = aside_in(&tx, &item.id)?;' \
   '            let put_aside = aside_in(&tx, &item.id)? && false;' \
   a_task_put_aside_takes_no_send_back
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::aside::; }
# DSKK17 (DSK22, afb95 on c8462063d L1) a 不對 whose step was not made stays so for good
kt '        self.sent_back_owed(project);' \
   '        if false { self.sent_back_owed(project); }' \
   a_send_back_with_no_step_is_made_good
# DSKK18 (DSK23, 18992 on c8462063d) what was held is sent on to the reviewers after a 不對
kt '        if held_done && rd(self.db.sent_back_now(&item.id))? {' \
   '        if held_done && rd(self.db.sent_back_now(&item.id))? && false {' \
   what_was_sent_back_while_held_is_not_sent_on
# DSKK20 (DSK24) who handed it in is waited for to review it
kt '        .filter(|r| **r != writer && **r != done.who)' \
   '        .filter(|r| **r != writer || **r == done.who)' \
   who_handed_it_in_is_not_waited_for_to_review_it
# DSKK21 (DSK23) room again after a 不對: the writer is not called
kt '                desk.everyone();' \
   '                let _ = desk;' \
   what_was_sent_back_while_held_is_not_sent_on
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_desk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::aside::; }
# DSKK22 (DSK23, 18992 on 592eff90f L1) it is called, and not told what failed
kd '        if !stepped && !self.db.sent_back_now(item)? {' \
   '        if !stepped {' \
   what_was_sent_back_while_held_is_not_sent_on
kl() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_lookback.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::aside::; }
# DSKK19 (DSK22) the work sent back is counted as done
kl '    Ok(walked && !db.sent_back_now(task)?)' \
   '    Ok(walked)' \
   a_send_back_with_no_step_is_made_good
# DNW82a (DSP21) who collects breaks it down, with the tool or not: no breakdown ever comes
kp '    if !cannot_work(store, id_of(&talk.collector)) {' \
   '    if !talk.collector.is_empty() {' \
   who_breaks_it_down_is_one_that_can
# DNW82b (DSP21) one with no tool is named all the same
kp '    if cannot_work(cx.store, &b.seat) {' \
   '    if b.seat.is_empty() {' \
   who_breaks_it_down_is_one_that_can
# DNW82c (DSP21) one named while a draft waits for it is not told
kp '    if let (Wrote::New(row), true) = (&w, to_break(&db, &project)?) {' \
   '    if let (Wrote::Refused(_), Wrote::New(row), true) = (&w, &w, to_break(&db, &project)?) {' \
   who_breaks_it_down_is_one_that_can
# DNW82d (DSP22) that nobody there can break it down is not said
kp '        can: !cannot_work(store, id_of(&seat)),' \
   '        can: !seat.is_empty(),' \
   nobody_that_can_break_it_down_is_said
# DNW83 (DSP21) which 怎麼試 nobody confirmed is not said to the page that makes the team
kp '    said["tests_unconfirmed"] = json!(unsure);' \
   '    let _ = unsure;' \
   who_breaks_it_down_is_one_that_can
cargo run -q --locked -p aib-xtask -- knife-control --name DSP0 \
  --mark crates/aibd/src/dev_flow_split.rs '/// The longest name or part, in characters.' \
  --run 'test dev_flow_split::tests::=24' --tail dev_flow_split::tests:: \
  -- cargo test -p aibd --locked --lib dev_flow_split::tests:: \
  --then --run 'test seat_input::tests::=1' --tail seat_input::tests:: \
  -- cargo test -p aibd --locked --lib seat_input::tests:: \
  --then --run 'test flow::tests::=1' --tail flow::tests:: \
  -- cargo test -p aib-store --locked --lib flow::tests::
