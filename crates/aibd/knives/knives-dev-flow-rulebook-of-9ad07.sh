#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.2, which rulebook a task follows and changes in force at once (流程規章 指定與即時
# 套用; FLOW 2.2 做法 r3, 18992 r1 L1-L3 N1 N2, aeb5c r3 L1): rulebook_of, the next cell, walked
# and 補審 (crates/aibd/src/dev_flow_rulebook.rs), the acts and their dry runs
# (crates/aibd/src/dev_flow_api.rs), the done's move read again in its transaction
# (crates/aibd/src/dev_flow_steps.rs), the claim's ruleset field (crates/aibd/src/dev_flow_tickets.rs)
# and version 8 (crates/aib-store/src/flow.rs). Each knife breaks one rule and must turn its own
# test red (scripts/knife.py: BITES only when the named test is among the failed); each still
# builds under RUSTFLAGS=-Dwarnings. Run from the repo root. Picked up by the crate-knives job
# (job rust, the default), as knives-dev-flow-rulebook-of-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kb() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_rulebook.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kk() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_desk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_tickets.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kf() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# DRO1 (2.2 做法 §0) rulebook_of reads the task's own level only, never a level above
kb '        .find_map(|(i, l)| l.set.as_deref().map(|r| (r, i)))' \
   '        .find_map(|(i, l)| l.set.as_deref().map(|r| (r, i)).filter(|_| i == 0))' \
   rulebook_of_is_the_first_level_up_that_names_one
# DRO2 (r2 M1) a send-back does not undo a review walked
kb '        if w.back {' \
   '        if false && w.back {' \
   walked_is_undone_by_a_send_back_and_a_review_after_hand_in_by_a_hand_in
# DRO3 (r3 M1, spec 543) a hand-in after 審成果 passed leaves it walked
kb '        } else if w.hand_in && after_hand_in(kind) {' \
   '        } else if false && w.hand_in && after_hand_in(kind) {' \
   walked_is_undone_by_a_send_back_and_a_review_after_hand_in_by_a_hand_in
# DRO4 (r2 §2 rule 3) a review walked this round is walked again
kb '        .find(|c| !(is_review(&c.kind) && skip(c)))' \
   '        .find(|c| !(is_review(&c.kind) && skip(c) && c.key.is_empty()))' \
   a_review_walked_this_round_is_passed_over
# DRO5 (r3 §2 表) 審做法 is walked by no unit
kb '        "review_plan" | "review_other" | "review_person" => Some(Unit::Minor),' \
   '        "review_other" | "review_person" => Some(Unit::Minor),' \
   each_review_has_its_unit
# DRO6 (§3) a task's own rules are not in the words
kb '    list(&mut out, word(LABEL_EXTRA, lang)?, extra);' \
   '    let _ = (LABEL_EXTRA, extra);' \
   a_tasks_own_rules_come_after_every_rule_of_the_rulebook
# DRO7 (18992 N2) names compared with their case
kb '    name.trim().to_lowercase()' \
   '    name.trim().to_owned()' \
   a_name_is_compared_without_case_and_a_builtin_by_its_four_words
# DRO8 (18992 N2) a built-in rulebook answers to its word key only, not its four words
kb '        Some(w) => w.iter().map(|x| name_key(x)).collect(),' \
   '        Some(_) => vec![name_key(name)],' \
   a_name_is_compared_without_case_and_a_builtin_by_its_four_words
# DRO9 (r2 M2) a small item accepted is counted for 補審 too
kb '        let rest = !started || done;' \
   '        let rest = !started || (done && minor.is_empty());' \
   a_review_put_back_before_work_asks_first_and_is_counted_again
# DRO10 (r2 M2) a review that was before the task already is counted again
kb '    !matches!((was, p_old), (Some(j), Some(q)) if is_before(j, q))' \
   '    !matches!((was, p_old), (Some(j), Some(q)) if is_before(j, q) && j > usize::MAX - 1)' \
   a_waiting_small_item_gets_its_backfill_at_once_and_waits_for_it
# DRO11 (18992 L2) 驗收 while a 補審 of the small item is not walked
ka '    if minor_accept && !pending.is_empty() {' \
   '    if false && minor_accept && !pending.is_empty() {' \
   a_waiting_small_item_gets_its_backfill_at_once_and_waits_for_it
# DRO12 (r2 L1) the confirmation compares N only, not the list
ka '    let same = ok.is_some_and(|o| o.n == items.len() && o.items_sha == sha);' \
   '    let same = ok.is_some_and(|o| o.n == items.len() && !sha.is_empty());' \
   the_same_count_of_other_small_items_is_409
# DRO13 (r2 M3) an edit is written without asking about 補審
ka '            confirm(snap, &[Row8::Version(row)], ok.as_ref(), &id, &now)' \
   '            confirm(snap, &[], ok.as_ref(), &id, &now).map(|v| { drop(row); v })' \
   a_review_put_back_before_work_asks_first_and_is_counted_again
# DRO14 (R11) an edit's dry run is not dry: it goes on to the write
ka '        return dry_answer(&snap, &[Row8::Version(row)]);' \
   '        let _ = dry_answer(&snap, &[Row8::Version(row)]);' \
   a_review_put_back_before_work_asks_first_and_is_counted_again
# DRO15 (r2 L1) the count is not made again in the write: the page's count is taken as it is
ka '    let (items, sha) = rb::counted(&needs);' \
   '    let (items, sha) = rb::counted(&rb::backfills(snap, snap));' \
   a_count_that_grew_since_the_dry_run_is_409_with_the_count_now
# DRO16 (§2 M2) a 補審 of a small item already waiting is not walked at once
ka $'    if let Wrote::New(row) = &w {\n        journal_new(&db, cx.store, FlowTable::RulebookVersions, &row.id);\n        // FLOW 2.3.8: an open graph page hears the new version (its own aggregate)\n        crate::dev_flow_graph::version_bumped(cx.store, row);\n        run_backfills(cx);' \
   $'    if let Wrote::New(row) = &w {\n        journal_new(&db, cx.store, FlowTable::RulebookVersions, &row.id);\n        crate::dev_flow_graph::version_bumped(cx.store, row);' \
   a_waiting_small_item_gets_its_backfill_at_once_and_waits_for_it
# DRO16b (aeb5c int6 L1) the 補審 asked for during a rollback are not looked at after it
kd '            if self.walk_pending_in(&snap, &minor) {' \
   '            if minor.is_empty() && self.walk_pending_in(&snap, &minor) {' \
   a_backfill_asked_during_a_rollback_is_walked_after_it
# DRO16c (aeb5c int7 M1) the switch on, or a start with it on, leaves the waiting 補審 there
kd $'        self.walk_all_pending();\n        self.desk.everyone();' '        self.desk.everyone();' \
   a_backfill_left_waiting_is_walked_when_the_plugin_is_on
# DRO17 (§1) a project names no rulebook
ka '    if is_project && b.rulebook.is_none() {' \
   '    if false && is_project && b.rulebook.is_none() {' \
   a_task_follows_the_first_level_up_that_names_a_rulebook
# DRO18 (§1) a rulebook not there is named all the same
ka '        usable(snap, r, "rulebook_gone")?;' \
   '        let _ = (usable, r);' \
   a_task_follows_the_first_level_up_that_names_a_rulebook
# DRO19 (§1, R24) a seat's token names a rulebook
ka '        FlowAct::RulebookAssign => WhoMay::PageOnly,' \
   '        FlowAct::RulebookAssign => WhoMay::PageAndSeat,' \
   a_task_follows_the_first_level_up_that_names_a_rulebook
# DRO20 (§1) an assign has no event
ka '            Row8::Assign(a) => journal_new(db, cx.store, FlowTable::Assigns, &a.id),' \
   '            Row8::Assign(a) => drop(a.id.clone()),' \
   a_task_follows_the_first_level_up_that_names_a_rulebook
# DRO21 (§3) a small item takes a task's own rules
ka '        if !Layers::of(&snap.items, &snap.broken).is_task(i) {' \
   '        if false && !Layers::of(&snap.items, &snap.broken).is_task(i) {' \
   a_tasks_own_rules_are_read_at_every_cell_after_the_rulebooks
# DRO22 (§3) 11 rules of a task's own are taken
ka '    if b.rules.len() > TASK_RULES_MAX {' \
   '    if b.rules.len() > TASK_RULES_MAX + 1 {' \
   a_tasks_own_rules_are_read_at_every_cell_after_the_rulebooks
# DRO23 (§4, 18992 N2) a new rulebook takes a name another has
ka '        if let Some(w) = rb::name_wrong(snap, &name, None) {' \
   '        if let Some(w) = rb::name_wrong(snap, &name, None).filter(|_| false) {' \
   a_name_taken_or_blank_is_400_and_the_name_stays
# DRO24 (§4) a built-in rulebook is deleted
ka '    if aib_store::flow::BUILTINS.contains(&book) {' \
   '    if false && aib_store::flow::BUILTINS.contains(&book) {' \
   a_rulebook_in_use_is_replaced_before_it_is_deleted_and_undelete_puts_back_the_rest
# DRO25 (§4) a rulebook in use is deleted with no replacement
ka '    if !users.is_empty() {' \
   '    if false && !users.is_empty() {' \
   a_rulebook_in_use_is_replaced_before_it_is_deleted_and_undelete_puts_back_the_rest
# DRO26 (§4) what named it is left naming the deleted one
ka '                rulebook: Some(to.to_owned()),' \
   '                rulebook: Some(book.to_owned()),' \
   a_rulebook_in_use_is_replaced_before_it_is_deleted_and_undelete_puts_back_the_rest
# DRO27 (r2 M3) undelete puts back a target changed since the delete
ka '        if latest.map(|a| a.id.as_str()) != Some(aid) {' \
   '        if false && latest.map(|a| a.id.as_str()) != Some(aid) {' \
   a_rulebook_in_use_is_replaced_before_it_is_deleted_and_undelete_puts_back_the_rest
# DRO28 (r2 M3) undelete is written without asking about 補審
ka '        let asked = confirm(snap, &rows, ok.as_ref(), &id, &now)?;' \
   '        let asked = confirm(snap, &[], ok.as_ref(), &id, &now)?;' \
   an_undelete_asks_about_backfill_first
# DRO29 (r2 L3) a rulebook is replaced by itself
ka '    if b.replace_with.as_deref() == Some(b.rulebook.as_str()) {' \
   '    if false && b.replace_with.as_deref() == Some(b.rulebook.as_str()) {' \
   replace_with_is_another_rulebook_that_is_there
# DRO30 (r2 L3) a replacement not there says rulebook_gone, as a deleted one
ka '        usable(snap, to, "rulebook_unknown")?;' \
   '        usable(snap, to, "rulebook_gone")?;' \
   replace_with_is_another_rulebook_that_is_there
# DRO31 (§2 rule 1, 2.2 做法 §0) a done reads 一般開發 as built, not the latest of its rulebook
kd '    let cells = match rb::latest_cells(snap, &book) {' \
   '    let cells = match rb::latest_cells(snap, &book).filter(|_| book.is_empty()) {' \
   a_review_taken_out_is_not_walked_by_the_next_done
# DRO32 (18992 L1) a done's move is not read again in its transaction
kd '        self.ready(f, check, Some(mv), w.last.clone(), Some(gate))' \
   '        self.ready(f, check, Some(mv), w.last.clone(), Some(gate).filter(|_| false))' \
   two_dones_decided_together_send_one_review
# DRO33 (§2) the step names 一般開發 whatever the task follows
kd '            ruleset: book,' \
   '            ruleset: RULEBOOK_GENERAL.to_owned(),' \
   the_claim_and_the_step_name_the_rulebook_version_and_language_followed
# DRO34 (§2) the step keeps another language than its words'
kd '        Ok((row, rules.ai_lang.to_owned(), own))' \
   '        Ok((row, rules.ai_lang.to_uppercase(), own))' \
   the_claim_and_the_step_name_the_rulebook_version_and_language_followed
# DRO35 (§3) the step's words leave out the task's own rules
kd '            &extra,' \
   '            &extra[..0],' \
   a_tasks_own_rules_are_read_at_every_cell_after_the_rulebooks
# DRO36 (§2) the claim's ruleset field says no version
kt '        checked(json!({ "ruleset": rulebook, "version": version })),' \
   '        checked(json!({ "ruleset": rulebook, "version": version.min(0) })),' \
   the_claim_and_the_step_name_the_rulebook_version_and_language_followed
# DRO37 (18992 L1) the other tasks are not read again in the move's transaction
ks '        if now != *seen {' \
   '        if false && now != *seen {' \
   a_unit_move_is_refused_when_the_unit_changed_and_a_round_is_sent_once
# DRO38 (18992 L1) a small item's review round is sent twice
ks '    if sent.is_some() {' \
   '    if false && sent.is_some() {' \
   a_unit_move_is_refused_when_the_unit_changed_and_a_round_is_sent_once
# DRO39 (aeb5c r2 L1) a plan is read outside its write's transaction
ks '            let snap = snapshot_in(&tx)?;' \
   '            let snap = Snapshot::default();' \
   a_plans_rows_are_written_together_or_not_at_all
# DRO40 (18992 N1) 快速通道's and 嚴格's version 1 is not the whole constant
ks '        let first = version_row(id, 1, builtin_json(table), BUILTIN_BY, &at, NOTE_BUILTIN);' \
   '        let first = version_row(id, 1, builtin_json(&table[..5]), BUILTIN_BY, &at, NOTE_BUILTIN);' \
   fast_and_strict_are_the_constants_and_a_version_6_file_gets_them

# DRO41 (2.2 r3 §2) 審做法 is never walked after the claim
kd '            REVIEW_PLAN => !rb::walked(&walks, REVIEW_PLAN) && !there(REVIEW_PLAN),' \
   '            REVIEW_PLAN => false && !rb::walked(&walks, REVIEW_PLAN) && !there(REVIEW_PLAN),' \
   a_plan_is_reviewed_after_the_claim_and_a_fail_sends_it_back_to_plan
# DRO42 (2.2 r3 §2) a plan that fails goes on to 寫程式, not back to 寫做法
kd '            back_next(w)' \
   '            fixed_next(w, CODE)' \
   a_plan_is_reviewed_after_the_claim_and_a_fail_sends_it_back_to_plan
# DRO43 (aeb5c L1) a small item's 補審 is counted once a task
kb '    minors.dedup();' \
   '    minors.dedup_by(|_, _| false);' \
   three_tasks_behind_a_review_put_back_count_once_and_the_first_to_step_walks_it
# DRO44 (aeb5c L1) another task of the small item walks 審做法 while one is in it
kd '            REVIEW_PLAN => !rb::walked(&walks, REVIEW_PLAN) && !there(REVIEW_PLAN),' \
   '            REVIEW_PLAN => !rb::walked(&walks, REVIEW_PLAN) && (true || !there(REVIEW_PLAN)),' \
   three_tasks_behind_a_review_put_back_count_once_and_the_first_to_step_walks_it
# DRO45 (2.2 §2, 18992 L2) a 補審 put before the task is never walked by its next step
kd '            if at.is_some_and(|p| rb::is_before(i, p)) && due(&w.cells[i]) {' \
   '            if at.is_some_and(|p| rb::is_before(i, p)) && due(&w.cells[i]) && false {' \
   three_tasks_behind_a_review_put_back_count_once_and_the_first_to_step_walks_it
# DRO46 (2.2 r3 §2) 自查 is never walked
kd '            REVIEW_SELF => !rb::walked(&mine, REVIEW_SELF),' \
   '            REVIEW_SELF => false && !rb::walked(&mine, REVIEW_SELF),' \
   a_strict_task_checks_itself_is_reviewed_and_waits_for_the_person
# DRO47 (2.2 §4 r2 L2, aeb5c L3) a seat's ticket passes 你審
kd '        if w.kind.as_deref() == Some(REVIEW_PERSON) && matches!(f.filer, Filer::Seat(_)) {' \
   '        if w.kind.as_deref() == Some(REVIEW_PERSON) && matches!(f.filer, Filer::Seat(_)) && false {' \
   a_strict_task_checks_itself_is_reviewed_and_waits_for_the_person
# DRO48 (18992 L3) the 驗收 passes while a task waits in 你審
ka '            if kind == REVIEW_PERSON || review_out || (own && !(back && t == item.id)) {' \
   '            if ((kind == REVIEW_PERSON || review_out) && false) || (own && !(back && t == item.id)) {' \
   a_strict_task_checks_itself_is_reviewed_and_waits_for_the_person
# DRO49 (18992 L3) the person's 對 on 你審 leaves the task there
ka '            passed_on(steps, &item.id, c);' \
   '            let _ = (steps, c);' \
   a_strict_task_checks_itself_is_reviewed_and_waits_for_the_person
# DRO50 (2.2 r3 §2) 自查 is filed by the review list, not the writer
kf '            (TicketKind::Review, ReviewOf::SelfCheck) => seats_in(c, item, Role::Write)?,' \
   '            (TicketKind::Review, ReviewOf::SelfCheck) => seats_in(c, item, Role::Review)?,' \
   a_strict_task_checks_itself_is_reviewed_and_waits_for_the_person
# DRO51 (aeb5c r3 L1) the small item's reviews after 交完成單 are not walked one at a time
kd '            k if rb::after_hand_in(k) => way.all && !rb::walked(&walks, k) && !review_held(c),' \
   '            k if rb::after_hand_in(k) => k == REVIEW_PERSON && way.all && !rb::walked(&walks, k) && !review_held(c),' \
   after_the_last_hand_in_the_small_items_reviews_go_one_at_a_time
# DRO52 (aeb5c N2, 18992 L3) the 驗收 does not wait for a small item's review sent
ka '            let review_out = kind == REVIEW && db.called_at(&step)?;' \
   '            let review_out = kind == REVIEW && db.called_at(&step)? && false;' \
   a_task_sent_back_after_review_hands_in_to_a_second_review_and_accept_waits
# DRO53 (aeb5c L2) 全部回到預設 is counted on the cells as they are, not the default
ka '        CellsFrom::Default => at(1),' \
   '        CellsFrom::Default => at(latest.version),' \
   a_restore_of_the_default_that_puts_a_review_before_work_asks_first
# DRO54 (aeb5c N1) the step keeps another version than its words were read from
kd '            ruleset_version: rules.version,' \
   '            ruleset_version: rules.version.min(1),' \
   a_review_put_in_is_the_next_cell_and_is_there_after_a_reopen
# DRO55 (afb95 N2, r3 §2 rule 2) the next cell is looked for in the cells the task moved under
kd '        let mut ahead = w.cells.iter().enumerate().skip(after);' \
   '        let mut ahead = w.old.iter().enumerate().skip(after);' \
   strict_to_loose_while_at_a_review_ends_with_the_accept_in_three_cases

# DRO56 (18992 2.2 r1 M1) a 補審 of cells the rulebook in force has not stays pending
kb '        .filter(|b| in_force(snap, b, &tasks))' \
   '        .filter(|b| in_force(snap, b, &tasks) || true)' \
   strict_to_loose_while_at_a_review_ends_with_the_accept_in_three_cases
# DRO57 (18992 2.2 r1 L1) the gate carries the other task's cell, not its last step
kd '        let others = others.iter().map(|o| (o.id.clone(), o.last.clone()));' \
   '        let others = others.iter().map(|o| (o.id.clone(), o.last.clone().and(o.kind.clone())));' \
   strict_to_loose_while_at_a_review_ends_with_the_accept_in_three_cases
# DRO58 (18992 2.2 r1 M2) a task landing in lookback does not walk its small item's 補審
kd '        if calls && after.to_kind == LOOKBACK {' \
   '        if calls && after.to_kind == LOOKBACK && false {' \
   a_waiting_tasks_backfill_is_walked_once_the_last_task_lands_in_lookback
# DRO59 (afb95 2.2 r1 N1) a 你審 cell's 對 does not bind its cell: its window is the small item's 驗收
ka '        p["cell"] = json!(c);' \
   '        let _ = (c, p.as_object_mut().map(|o| o.remove("cell")));' \
   a_person_cells_ok_and_the_accept_ask_for_different_things
# DRO80 (2.2 page, 拆解頁選單) assigned reads the project's own row, not the item's
ka '    v["assigned"] = json!(rb::assigned(snap, &i.id));' \
   '    v["assigned"] = json!(rb::assigned(snap, &i.project));' \
   a_read_says_what_an_item_names_itself
# DRO81 (2.2 page, 「跟上層:X」) follows says the level it came from, not the rulebook
ka '    v["follows"] = json!(rb::rulebook_of_item(snap, &i.id).map(|(r, _)| r));' \
   '    v["follows"] = json!(rb::rulebook_of_item(snap, &i.id).map(|(_, from)| from));' \
   a_read_says_the_rulebook_an_item_follows
# DRO82 (2.2 page, 另加規章) task_rules are bare text, not {text}
ka '        .map(|text| json!({ "text": text }))' \
   '        .map(|text| json!(text))' \
   a_read_says_a_tasks_own_rules
# DRO83 (2.2 page, 這個專案用) the tree says projects.ruleset, not the project's latest assign
ka '    let rulebook = rb::project_rulebook(&snap, &t.project.id);' \
   '    let rulebook = t.project.ruleset.clone();' \
   the_tree_says_the_rulebook_its_project_names
# DRO84 (2.2 r3 N1, 單子頁「· 語言」) a step's ai_lang is looked up by its item
ka '        v["ai_lang"] = json!(db.step_lang(&s.id).map_err(read_failed)?);' \
   '        v["ai_lang"] = json!(db.step_lang(&s.item).map_err(read_failed)?);' \
   a_step_read_says_the_language_its_words_were_made_in
# DRO85 (2.2 §4, 「從 X 複製」) a copy's version 1 does not name its source
ka '        let note = aib_store::flow::copy_note(&from);' \
   '        let note = aib_store::flow::NOTE_COPY.to_owned();' \
   the_list_says_what_a_rulebook_was_copied_from
# The page (2.2 做法 r3 page part, aeb5c 測試對照 N3): each turns the_page_is_checked_without_a_browser red
# (apps/web/test/ws-static.test.cjs, devflow_* of FLOW 2.2).
# DRO60 (2.2 §2 補審先問) the first send is the write itself, not a dry_run
kp "    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { dry_run: true, idem_key: newKey() })); } finally { BF.busy = false; }" \
   "    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: newKey() })); } finally { BF.busy = false; }"
# DRO61 (2.2 §2) 取消 sends it anyway
kp "  function bfNo() { BF.ask = null; drawAsk(); }" \
   "  function bfNo() { bfYes(); }"
# DRO62 (2.2 §2, r2 L1) 確認 sends without the backfill_ok AIB counted
kp "    rbSend(Object.assign({}, a.body, { backfill_ok: { n: a.n, items_sha: a.sha } }), a.done);" \
   "    rbSend(Object.assign({}, a.body), a.done);"
# DRO63 (2.2 §2, r2 L1) a count changed since (409 backfill_changed) is not asked again
kp "      return bfAsk(base, r.body, done);" \
   "      return drawAsk();"
# DRO64 (2.2 §2) a change that backfills nothing is asked about too
kp "    if (Number(r.body.backfill) > 0) return bfAsk(body, r.body, done);" \
   "    if (Number(r.body.backfill) >= 0) return bfAsk(body, r.body, done);"
# DRO65 (2.2.4) 換掉並刪除 sends no replace_with
kp "    bfSend({ type: 'dev_flow_rulebook_delete', rulebook: d.id, replace_with: d.to }, () => { RB.del = null; });" \
   "    bfSend({ type: 'dev_flow_rulebook_delete', rulebook: d.id }, () => { RB.del = null; });"
# DRO66 (2.2.4) a blank name is sent
kp "    if (!name) { rbSay(W.rbl_e_name); return ''; }" \
   "    if (!name) { rbSay(W.rbl_e_name); return ' '; }"
# DRO67 (2.2.1) 跟上層 is sent as an empty id, not null
kp "    sel.addEventListener('change', () => bfSend({ type: 'dev_flow_rulebook_assign', target: { item: it.id }, rulebook: sel.value || null }, loadTree));" \
   "    sel.addEventListener('change', () => bfSend({ type: 'dev_flow_rulebook_assign', target: { item: it.id }, rulebook: sel.value }, loadTree));"
# DRO68 (2.2.1) an item with its own rulebook says 跟上層 with its own name, not the level above's
kp "    const up = el('option', '', fill(W.as_follow, { name: rbNameOf(own ? aboveOf(it) : it.follows) }));" \
   "    const up = el('option', '', fill(W.as_follow, { name: rbNameOf(it.follows) }));"
# DRO69 (2.2.3) a blank extra rule is sent
kp "    const rules = TR.lines.map((t) => String(t).trim()).filter(Boolean);" \
   "    const rules = TR.lines.map((t) => String(t).trim());"
# DRO70 (2.2.3) eleven extra rules are sent
kp "    if (rules.length > 10) return treeSay(W.ta_e_many);" \
   "    if (rules.length > 11) return treeSay(W.ta_e_many);"
# DRO71 (2.2.3) 「+N 條」 is not shown by the task's name
kp "    if (extra) li.appendChild(el('span', 'dfst', fill(W.ta_plus, { n: extra })));" \
   "    if (extra < 0) li.appendChild(el('span', 'dfst', fill(W.ta_plus, { n: extra })));"
# DRO72 (2.2 §2 測 14, r3 N1) a ticket shows the version of the step it moved, not the step that gave it
kp "  function stepOf(steps, t) { let got = null; for (const s of steps) if (s.ticket !== t.id && String(s.at) <= String(t.at)) got = s; return got; }" \
   "  function stepOf(steps, t) { let got = null; for (const s of steps) if (String(s.at) <= String(t.at)) got = s; return got; }"
# DRO73 (2.2.4 你審, 18992 L3) the 你審 cell is not found, its 對 goes as the small item's 驗收
kp "    return c && c.kind === 'review_person' ? key : 'minor_accept';" \
   "    return c && c.kind === 'review_other' ? key : 'minor_accept';"
# DRO74 (18992 L3) 409 not_waiting_on_this does not name what must pass first
kp "    if (r.code === 'not_waiting_on_this') {" \
   "    if (r.code === 'not_waiting') {"
# DRO75 (R16) dev_flow.rulebook.assigned does not read the tree again
kp '          if (openId && blk.includes('"'"'"type":"'"'"' + EV_ASSIGNED + '"'"'"'"'"')) loadTree();' \
   '          if (openId && blk.includes('"'"'"type":"'"'"' + EV_ASSIGNED + '"'"'"'"'"')) loadRb();'
# DRO76 (2.2.4) the list draws one rulebook only
kp "    for (const b of RB.list) {" \
   "    for (const b of RB.list.slice(0, 1)) {"
# DRO77 (2.2 §2) 409 backfill_pending is not said
kp "  const ACC_WHY = { backfill_pending: 'a_backfill', " \
   "  const ACC_WHY = { "
# DRO78 (2.2.4) a rulebook in use is not listed with a choice of what replaces it
kp "    if (r.code === 'rulebook_in_use' && body.type === 'dev_flow_rulebook_delete') {" \
   "    if (r.code === 'rulebook_in_use' && false) {"
# DRO79 (2.2.1) 跟上層 is not grey
kp "    const sel = el('select', 'dfsel' + (own ? '' : ' dffollow'));" \
   "    const sel = el('select', 'dfsel');"
# DRO86 (2.2 §4) a rulebook copied says 「複製來的」, not 「從 X 複製」
kp "    if (!b.builtin && typeof b.copied_from === 'string' && b.copied_from) return fill(W.rbl_fit_from, { name: rbNameOf(b.copied_from) });" \
   "    if (false) return fill(W.rbl_fit_from, { name: rbNameOf(b.copied_from) });"
# ---- FLOW 2.3.5 (做法 r2 §4): where a review's failure sends the work ----
# DRO87 (test 1) a review's written failure is not read: the default
kd '        .filter(|_| rb::exit_joined(kind))' \
   '        .filter(|_| rb::exit_joined(kind) && false)' \
   a_reviews_written_failure_sends_the_work_back_to_the_plan
# DRO88 (test 1) the writer is not told its work went back to 寫做法
kn '            PLAN => Ask::Back(DO_CLAIM),' '            PLAN => Ask::Rest,' \
   a_reviews_written_failure_sends_the_work_back_to_the_plan
# DRO89 (test 1) the step's words do not say which lines failed
kd '            CODE | PLAN if m.sent_back() => {' \
   '            CODE if m.sent_back() => {' \
   a_reviews_written_failure_sends_the_work_back_to_the_plan
# DRO90 (test 2) a fail to 寫做法 is no send-back: 審做法 is skipped the second time
kb '        "plan" => from != "claim",' \
   '        "plan" => from == "review_plan",' \
   a_reviews_written_failure_sends_the_work_back_to_the_plan
# DRO91 (test 3) 不對 always goes to 寫程式
kd '        let next = back_next(&w);' \
   '        let next = fixed_next(&w, CODE);' \
   a_persons_not_ok_goes_where_its_cell_says_and_its_note_names_that_cell
# DRO92 (test 10) the letter names 寫程式 for work sent back to 寫做法
kk '        _ => format!("{item} 任務在 {cell} 格,輪到你"),' \
   '        _ => format!("{item} 任務在 code 格,輪到你"),' \
   a_persons_not_ok_goes_where_its_cell_says_and_its_note_names_that_cell
# DRO93 (test 10) the letter sent again does not name the 不對 it answers
kk '            back: if writer { self.back_of(&k.item)? } else { None },' \
   '            back: if writer && letters > 9 { self.back_of(&k.item)? } else { None },' \
   a_persons_not_ok_goes_where_its_cell_says_and_its_note_names_that_cell
# DRO94 (test 9) after the person's act no seat is looked at
kk '        if changes && (status == StatusCode::OK || status == StatusCode::CONFLICT) {' \
   '        if changes && seat.is_some() && status != StatusCode::ACCEPTED {' \
   a_plan_sent_back_reaches_the_writer_named_after
# DRO95 (test 4) a done the person sent back still lights 合回
kd '    out.lit = !lost && !sent_back && out.passed.len() >= out.need;' \
   '    out.lit = !lost && (!sent_back || !out.passed.is_empty()) && out.passed.len() >= out.need;' \
   a_not_ok_in_the_lookback_goes_to_the_code
# DRO102 (001c4 int12) the step's words are read before the review that sends it back is kept
kd '                    Some(b) => Some(b.clone()),' \
   '                    Some(b) => self.last_back(&item.id)?.filter(|l| l != b),' \
   a_reviews_written_failure_sends_the_work_back_to_the_plan
# DRO96 (test 5) a cell gone takes another kind's default
kd '    let usual = if kind == REVIEW_PLAN { PLAN } else { CODE };' \
   '    let usual = if kind != REVIEW { PLAN } else { CODE };' \
   a_failure_of_a_cell_gone_from_the_rulebook_goes_to_its_default
# DRO97 (test 11) a task waiting in 回頭看 is taken for one not handed in
kd 'const UNIT_HANDED: [&str; 3] = [REVIEW, REVIEW_PERSON, LOOKBACK];' \
   'const UNIT_HANDED: [&str; 3] = [REVIEW, REVIEW_PERSON, REVIEW];' \
   a_task_sent_back_to_the_plan_leaves_the_other_where_it_is
# DRO98 (test 12) two plans sent back hold each other for good
kd '        if !open.code.is_empty() || (new && !open.plan.is_empty()) {' \
   '        if !open.code.is_empty() || ((new || replan) && !open.plan.is_empty()) {' \
   two_plans_sent_back_do_not_hold_each_other_and_hold_a_new_task
# DRO99 (test 12) a plan sent back does not hold a new task
kd '            PLAN if is_back(&from, &to) => &mut out.plan,' \
   '            PLAN if is_back(&from, &to) && from == LOOKBACK => &mut out.plan,' \
   two_plans_sent_back_do_not_hold_each_other_and_hold_a_new_task

# DRO100 (18992 L1) passes from before the person's 不對 light 合回 on the done handed in again
kd '        if !sent_back && c.about.as_deref().is_some_and(before_back) {' \
   '        if sent_back && c.about.as_deref().is_some_and(before_back) {' \
   a_not_ok_in_the_lookback_goes_to_the_code

# DRO101 (afb95 2.3.5 N1) a 不對 whose ticket is not there is taken for none
kd '    (at, said_no.is_some() && at.is_none())' '    (at, said_no.is_some() && at.is_some() && ids.is_empty())' \
   a_no_whose_ticket_is_not_there_keeps_the_merge_dark

# DRO0 the control: a change to a comment only must leave every 2.2 test green (R18)
python3 -I - crates/aibd/src/dev_flow_rulebook.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// Whether the cell at `i` is before a task at `p`."
names = [
    "dev_flow_rulebook::tests::rulebook_of_is_the_first_level_up_that_names_one",
    "dev_flow_rulebook::tests::the_next_cell_is_read_in_the_latest_cells",
    "dev_flow_rulebook::tests::a_review_walked_this_round_is_passed_over",
    "dev_flow_rulebook::tests::walked_is_undone_by_a_send_back_and_a_review_after_hand_in_by_a_hand_in",
    "dev_flow_rulebook::tests::each_review_has_its_unit",
    "dev_flow_rulebook::tests::fast_and_strict_check_and_have_their_words",
    "dev_flow_rulebook::tests::a_tasks_own_rules_come_after_every_rule_of_the_rulebook",
    "dev_flow_rulebook::tests::a_name_is_compared_without_case_and_a_builtin_by_its_four_words",
    "dev_flow_api::tests::a_task_follows_the_first_level_up_that_names_a_rulebook",
    "dev_flow_api::tests::the_claim_and_the_step_name_the_rulebook_version_and_language_followed",
    "dev_flow_api::tests::a_review_taken_out_is_not_walked_by_the_next_done",
    "dev_flow_api::tests::a_review_put_back_before_work_asks_first_and_is_counted_again",
    "dev_flow_api::tests::a_count_that_grew_since_the_dry_run_is_409_with_the_count_now",
    "dev_flow_api::tests::the_same_count_of_other_small_items_is_409",
    "dev_flow_api::tests::a_waiting_small_item_gets_its_backfill_at_once_and_waits_for_it",
    "dev_flow_api::tests::two_dones_decided_together_send_one_review",
    "dev_flow_api::tests::a_tasks_own_rules_are_read_at_every_cell_after_the_rulebooks",
    "dev_flow_api::tests::a_new_rulebook_is_a_copy_and_changing_it_leaves_the_first",
    "dev_flow_api::tests::a_name_taken_or_blank_is_400_and_the_name_stays",
    "dev_flow_api::tests::a_rulebook_in_use_is_replaced_before_it_is_deleted_and_undelete_puts_back_the_rest",
    "dev_flow_api::tests::replace_with_is_another_rulebook_that_is_there",
    "dev_flow_api::tests::an_undelete_asks_about_backfill_first",
    "dev_flow_api::tests::a_plan_is_reviewed_after_the_claim_and_a_fail_sends_it_back_to_plan",
    "dev_flow_api::tests::a_strict_task_checks_itself_is_reviewed_and_waits_for_the_person",
    "dev_flow_api::tests::after_the_last_hand_in_the_small_items_reviews_go_one_at_a_time",
    "dev_flow_api::tests::a_task_sent_back_after_review_hands_in_to_a_second_review_and_accept_waits",
    "dev_flow_api::tests::three_tasks_behind_a_review_put_back_count_once_and_the_first_to_step_walks_it",
    "dev_flow_api::tests::a_restore_of_the_default_that_puts_a_review_before_work_asks_first",
    "dev_flow_api::tests::a_review_put_in_is_the_next_cell_and_is_there_after_a_reopen",
    "dev_flow_api::tests::strict_to_loose_while_at_a_review_ends_with_the_accept_in_three_cases",
    "dev_flow_api::tests::a_waiting_tasks_backfill_is_walked_once_the_last_task_lands_in_lookback",
    "dev_flow_api::tests::a_person_cells_ok_and_the_accept_ask_for_different_things",
    "dev_flow_api::tests::a_read_says_what_an_item_names_itself",
    "dev_flow_api::tests::a_read_says_the_rulebook_an_item_follows",
    "dev_flow_api::tests::a_read_says_a_tasks_own_rules",
    "dev_flow_api::tests::the_tree_says_the_rulebook_its_project_names",
    "dev_flow_api::tests::a_step_read_says_the_language_its_words_were_made_in",
    "dev_flow_api::tests::the_list_says_what_a_rulebook_was_copied_from",
    "dev_flow_api::tests::a_reviews_written_failure_sends_the_work_back_to_the_plan",
    "dev_flow_api::tests::a_persons_not_ok_goes_where_its_cell_says_and_its_note_names_that_cell",
    "dev_flow_api::tests::a_plan_sent_back_reaches_the_writer_named_after",
    "dev_flow_api::tests::a_not_ok_in_the_lookback_goes_to_the_code",
    "dev_flow_api::tests::a_failure_of_a_cell_gone_from_the_rulebook_goes_to_its_default",
    "dev_flow_api::tests::a_task_sent_back_to_the_plan_leaves_the_other_where_it_is",
    "dev_flow_api::tests::two_plans_sent_back_do_not_hold_each_other_and_hold_a_new_task",
]
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DRO0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
oks = {ln.split()[1] for ln in out.splitlines()
       if ln.startswith("test ") and ln.rstrip().endswith(" ok")}
ran = sum(1 for n in names if n in oks)
ok = p.returncode == 0 and ran == len(names)
print(f"KNIFE DRO0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
