#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 5.2.1, 5.2.2 and 5.2.4, the summary of a breakdown and the team (乙段 5.2 做法 r3b;
# 18992 r1/r2, aeb5c r3/r3b): crates/aibd/src/dev_flow_summary.rs, crates/aibd/src/dev_flow_team.rs,
# the rules of crates/aib-store/src/flow.rs they answer with (dev-flow.sqlite version 14) and the
# page apps/web/dist/dev-flow-summary.js. Each knife breaks one protection and must turn its own
# test red (scripts/knife.py: BITES only when the named test is among the failed); the DSM / DTM
# number in a test's comment is the test's. Run from the repo root. Picked up by the crate-knives
# job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_summary.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_summary::tests::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_team.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_team::tests::; }
kf() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_summary::tests::; }
kg() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_team::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }

# DSM1 (DSM1, r2 M1) AIB does not find an order backwards itself
kd '        if pb > pa {' \
   '        if pb > pa && false {' \
   aib_finds_the_order_backwards_itself_and_a_fix_of_one_parent
# DSM2 (DSM1) a swap is offered across parents
kd '            let fix = now.same_parent(a, b).then(|| Fix {' \
   '            let fix = (now.here(a) || now.here(b)).then(|| Fix {' \
   aib_finds_the_order_backwards_itself_and_a_fix_of_one_parent
# DSM3 (DSM1) an item needed and put aside is not 少了前面
kd '        if now.out.contains(b) {' \
   '        if now.out.contains(b) && false {' \
   aib_finds_the_order_backwards_itself_and_a_fix_of_one_parent
# DSM4 (DSM6, 18992 r2 N1) a reply past 64 KiB is read
kd '    if text.len() > REPLY_MAX {' \
   '    if text.len() > REPLY_MAX * 2 {' \
   a_reply_is_read_in_its_one_shape_and_checked
# DSM5 (DSM6, r2 N1) 101 findings are read
kd '    if r.findings.len() > FINDINGS_MAX {' \
   '    if r.findings.len() > FINDINGS_MAX + 1 {' \
   a_reply_is_read_in_its_one_shape_and_checked
# DSM6 (DSM6, r2 N1) a finding of 51 items is read
kd '    if r.findings.iter().any(many) {' \
   '    if r.findings.iter().any(many) && false {' \
   a_reply_is_read_in_its_one_shape_and_checked
# DSM7 (DSM6, R29) a reply with a key of its own is read
kd $'#[serde(deny_unknown_fields)]\npub(crate) struct Reply {' \
   $'pub(crate) struct Reply {' \
   a_reply_is_read_in_its_one_shape_and_checked
# DSM8 (DSM6, R33) a finding naming an item of another project is taken
kd '    if f.items.iter().any(|i| !now.here(i)) {' \
   '    if f.items.iter().any(|i| !now.here(i)) && false {' \
   a_reply_is_read_in_its_one_shape_and_checked
# DSM9 (DSM6) a swap of two items of different parents fits
kd '            (SWAP, [a, b]) => a != b && now.same_parent(a, b),' \
   '            (SWAP, [a, b]) => a != b,' \
   a_reply_is_read_in_its_one_shape_and_checked
# DSM10 (DSM6) a kind of its own is taken
kd '    if !KINDS.contains(&f.kind.as_str()) {' \
   '    if false && !KINDS.contains(&f.kind.as_str()) {' \
   a_reply_is_read_in_its_one_shape_and_checked
# DSM11 (DSM5, aeb5c r3 L1 knife) from_rows carries the rows' words, not their ids
kd '            "from_rows": own["from_rows"].clone(),' \
   '            "from_rows": v.breakdown.as_ref().map(|b| b.rows_skipped_json.clone()),' \
   a_reading_seat_is_given_the_breakdowns_words_only
# DSM12 (DSM5, R32) an item gives the reading seat a field past the breakdown's own
kd '            "deferred": now.out.contains(id),' \
   '            "deferred": now.out.contains(id), "tree": own.clone(),' \
   a_reading_seat_is_given_the_breakdowns_words_only
# DSM13 (DSM2, R24) N not the page's is taken
kd '    if chars != b.chars {' \
   '    if false && chars != b.chars {' \
   a_round_starts_once_with_what_the_page_showed
# DSM14 (DSM2) a stale tree_rev is taken
kd '    if b.tree_rev != view.project.tree_rev {' \
   '    if false && b.tree_rev != view.project.tree_rev {' \
   a_round_starts_once_with_what_the_page_showed
# DSM15 (DSM2) a brand named twice is taken
kd '        if !aib_seatopen::AIB2_BRANDS.contains(&brand.as_str()) || !once.insert(brand) {' \
   '        if !aib_seatopen::AIB2_BRANDS.contains(&brand.as_str()) || (!once.insert(brand) && false) {' \
   a_round_starts_once_with_what_the_page_showed
# DSM16 (DSM4, 18992 r1 M2) a seat that changes files reads
kd '        if meta.mode.as_deref() != Some("safe") {' \
   '        if false && meta.mode.as_deref() != Some("safe") {' \
   a_reading_seat_is_open_of_its_brand_and_read_only
# DSM17 (DSM4, R33) a seat of another brand reads for this one
kd '        if meta.provider != b.brand {' \
   '        if false && meta.provider != b.brand {' \
   a_reading_seat_is_open_of_its_brand_and_read_only
# DSM18 (DSM4, r3 L2) a model the seat never had is made up
kd '        row.model = meta.model.filter(|m| !m.is_empty());' \
   '        row.model = meta.model.or_else(|| Some(b.brand.clone()));' \
   a_reading_seat_is_open_of_its_brand_and_read_only
# DSM19 (DSM8, 18992 r1 L1) the round running shows what the brands said
kd '                "named": named.len(),' \
   '                "named": named.len(), "said": rows.iter().map(|f| f.finding_json.clone()).collect::<Vec<_>>(),' \
   a_round_running_reads_only_how_many_answered
# DSM20 (DSM8) a round is merged before every brand ended
kd '    if !left_of(&r, &rows).is_empty() {' \
   '    if false && !left_of(&r, &rows).is_empty() {' \
   a_round_running_reads_only_how_many_answered
# DSM21 (DSM10, aeb5c r3b N1) a move while reading is not 要重新算
kd '        "stale_at_end": z.tree_rev_end != z.tree_rev,' \
   '        "stale_at_end": z.tree_rev_end != z.tree_rev && false,' \
   a_move_while_reading_marks_the_summary_to_count_again
# DSM22 (DSM7, 5.2.2) two brands' same swap are two rows
kd '            x.items.sort();' \
   '            x.items.reverse();' \
   findings_merge_by_kind_items_and_fix_never_forced
# DSM23 (DSM7) a row says not which brands found it
kd '            by.push(json!({ "brand": s.brand, "model": s.model }));' \
   '            by.truncate(0);' \
   findings_merge_by_kind_items_and_fix_never_forced
# DSM24 (DSM7) a row about the order with no fix says 先改
kd '            !r["fix"].is_null() && r["kind"].as_str().is_some_and(|k| ORDER_KINDS.contains(&k))' \
   '            r["kind"].as_str().is_some_and(|k| ORDER_KINDS.contains(&k))' \
   findings_merge_by_kind_items_and_fix_never_forced
# DSM25 (DSM9, L1) AIB's own row does not make the headline
kd '    let headline = if changes(&merged) > 0 {' \
   '    let headline = if changes(&merged) > 99 {' \
   the_time_ends_a_round_with_what_came
# DSM26 (DSM9) a brand's end writes no event
kd '        journal_new(db, store, FlowTable::SummaryFindings, &id);' \
   '        let _ = (store, &id);' \
   the_time_ends_a_round_with_what_came
# DSM27 (DSM9) a summary writes no event
kd '        journal_new(db, store, FlowTable::Summaries, &z.id);' \
   '        let _ = (store, &z.id);' \
   the_time_ends_a_round_with_what_came
# DSM28 (DSM11, 第 7.1 節) 還是照這樣開始 does not say what the person saw
kd '            i64::try_from(order_rows(&rows)).unwrap_or(i64::MAX)' \
   '            i64::try_from(order_rows(&rows).saturating_sub(1)).unwrap_or(i64::MAX)' \
   going_on_as_it_is_records_the_rows_seen
# DSM29 (DSM2, 18992 r1 L1) two rounds run at once
kf '            if running_in(&tx, &r.project)?.is_some() {' \
   '            if running_in(&tx, &r.project)?.is_some() && false {' \
   a_round_starts_once_with_what_the_page_showed
# DSM30 (DSM8) a brand ends twice
kf '            if done || ended || first {' \
   '            if done || (ended && false) || first {' \
   a_round_running_reads_only_how_many_answered
# DSM31 (DSM10, aeb5c r3b N1) the end's tree_rev is the start's
kf '                tree_rev_end: p.tree_rev,' \
   '                tree_rev_end: p.tree_rev.min(r.tree_rev),' \
   a_move_while_reading_marks_the_summary_to_count_again
# DSM32 (DSM9) a round gets a second summary
kf '            if done {' \
   '            if done && false {' \
   the_time_ends_a_round_with_what_came
# DSM33 (DSM-S1) a version 13 file is not brought to the summary version
ks '    if from < V_SUMMARY {' \
   '    if from < V_SUMMARY && false {' \
   a_version_13_file_comes_to_the_summary_version_with_every_table
# DSM34 (DSM14, R2 R15) the summary page reads on a timer
python3 -I scripts/knife.py apps/web/dist/dev-flow-summary.js \
   "  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   "  setInterval(load, 5000); document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   --expect-fail the_page_shows_the_summary_and_team_from_the_routes_and_events \
   -- cargo test -p aibd --locked --lib dev_flow_summary::tests::
# DSM35 (DSM14, R22) a word of the page is not the glossary's
python3 -I scripts/knife.py apps/web/dist/dev-flow-summary.js \
   't_e_bad: "목록에 없는 것이 있어 다시 읽었습니다.",' \
   't_e_bad: "목록에 없음.",' \
   --expect-fail the_page_shows_the_summary_and_team_from_the_routes_and_events \
   -- cargo test -p aibd --locked --lib dev_flow_summary::tests::

# DTM1 (DTM1, 18992 r1 M1 knife) a writer's brand is read from the list of brands, not pipe_modes
kb() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_brand.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib "$4"; }
kb '    aib_seatopen::pipe_modes(brand).contains(&mode)' \
   '    aib_seatopen::PIPE_PROVIDERS.contains(&brand)' \
   a_writer_is_a_brand_that_writes_on_this_machine dev_flow_team::tests::
# DTM1b (r12b E) a program not on this machine is taken as there
kb '    if crate::workspace::brand_ready(brand, policy).is_err() {' \
   '    if crate::workspace::brand_ready(brand, policy).is_err() && brand.is_empty() {' \
   what_this_machine_has_of_a_brand_is_said dev_flow_brand::tests::
# DTM1c (r12a §0) a brand that takes no copy writes
kb '    if !copies {' '    if !copies && !works {' \
   who_writes_and_who_reviews dev_flow_brand::tests::
# DTM1e (afb95 0b9a8e68e M1) a file that is not its maker's is run for its version
kb '    if (ask.signed)(brand, &real).ok()? != listed.signer {' \
   '    if (ask.signed)(brand, &real).ok()? != listed.signer && brand.is_empty() {' \
   a_program_is_asked_its_version_only_when_its_maker_signed_it dev_flow_brand::tests::
# DTM1f (afb95 0b9a8e68e N2) another version than AIB starts is taken
kb '    (!measured).then_some(VERSION)' '    (!measured && brand.is_empty()).then_some(VERSION)' \
   a_program_is_asked_its_version_only_when_its_maker_signed_it dev_flow_brand::tests::
# DTM1d (r12a §0) a brand with safe seats only reviews
kb '    review_why(works(brand), has_flow_tool(brand), has)' '    has.filter(|_| !brand.is_empty())' \
   who_writes_and_who_reviews dev_flow_brand::tests::
# DTM1g (BRD2) a brand that works and has no tool of the flow reviews: its task waits for ever
kb '    if !tool {' '    if !tool && !works {' \
   who_writes_and_who_reviews dev_flow_brand::tests::
# DTM1h (BRD4) a brand AIB gives no tool of the flow is said to have it
kb '    FLOW_TOOL_BRANDS.contains(&brand)' '    FLOW_TOOL_BRANDS.contains(&brand) || brand == "grok"' \
   the_brands_with_the_flows_tool_are_the_ones_opened_with_it dev_flow_brand::tests::
# DTM2 (DTM1) a read-only brand writes
kt '        if let Some(why) = why {' \
   '        if let Some(why) = why.filter(|w| w.is_empty()) {' \
   a_writer_is_a_brand_that_writes_on_this_machine
# DTM3 (DTM3, r3 L2) a brand with no model said gets one made up
kt '            None => b.default.clone(),' \
   '            None => Some(brand.to_owned()),' \
   a_new_brand_gets_its_default_model_or_null
# DTM4 (DTM3) a model of another brand is taken
kt '            Some(m) if b.models.iter().any(|x| x == m) => Some(m.to_owned()),' \
   '            Some(m) if true || b.models.iter().any(|x| x == m) => Some(m.to_owned()),' \
   a_new_brand_gets_its_default_model_or_null
# DTM5 (DTM4) a writer reviews
kt '            && !NOT_FOR_WRITER.contains(&s.role.as_str());' \
   '            && !s.role.is_empty();' \
   roles_fit_the_seat
# DTM6 (DTM4) the reviewer writes
kt '    if !FOR_REVIEWER.contains(&r.role.as_str()) && !c.person_role(&r.role) {' \
   '    if false && !FOR_REVIEWER.contains(&r.role.as_str()) && !c.person_role(&r.role) {' \
   roles_fit_the_seat
# DTM7 (DTM5, 第 7.3 節) a minor item has two writers
kt '            if !taken.insert(m.as_str()) {' \
   '            if !taken.insert(m.as_str()) && false {' \
   every_minor_item_has_one_writer
# DTM8 (DTM5) a minor item put aside still needs a writer
kt '        .find(|m| !aside.contains(*m) && !taken.contains(m.as_str()))' \
   '        .find(|m| aside.contains(*m) || !taken.contains(m.as_str()))' \
   every_minor_item_has_one_writer
# DTM9 (DTM5) a task is taken as a minor item
kt '            if !minors.contains(m) {' \
   '            if false && !minors.contains(m) {' \
   every_minor_item_has_one_writer
# DTM10 (DTM6) any seat proposes the team
kt '    if breaker.seat != who || !breaker.member {' \
   '    if false && (breaker.seat != who || !breaker.member) {' \
   the_breaker_proposes_and_the_person_restores
# DTM11 (DTM6) the page proposes as the breaker
kt '        TeamAct::Propose => Err(breaker_only()),' \
   '        TeamAct::Propose => propose_answer(cx, key, body, fresh),' \
   the_breaker_proposes_and_the_person_restores
# DTM12 (DTM6) 還原 is the latest version, not the AI's
kt '        plan_json: ai.plan_json.clone(),' \
   '        plan_json: plans.last().map_or(String::new(), |p| p.plan_json.clone()),' \
   the_breaker_proposes_and_the_person_restores
# DTM13 (DTM6) the breaker's version is not the AI's
kt '        from_ai: true,' \
   '        from_ai: false,' \
   the_breaker_proposes_and_the_person_restores
# DTM14 (DTM6) a persona neither listed nor added is taken
kt '        let persona_ok = self.lists.personas.iter().any(|(u, _)| u == persona)' \
   '        let persona_ok = true || self.lists.personas.iter().any(|(u, _)| u == persona)' \
   the_breaker_proposes_and_the_person_restores
# DTM15 (DTM6) a version writes no event
kt '        journal_new(db, cx.store, FlowTable::TeamPlans, &row.id);' \
   '        let _ = (journal_new, cx.store, FlowTable::TeamPlans, &row.id);' \
   the_breaker_proposes_and_the_person_restores
# DTM16 (DTM6) a version is not the next number
kg '                version: last.unwrap_or(0) + 1,' \
   '                version: last.unwrap_or(0) + 1 + i64::from(last.is_some()),' \
   the_breaker_proposes_and_the_person_restores
# DTM17 (DTM9) a plan that names one reviewer has one: what they pass is never merged
kt '    if plan["reviewer"].is_object() && !plan["reviewer2"].is_object() {' \
   '    if plan["reviewer"].is_array() && !plan["reviewer2"].is_object() {' \
   two_review_from_the_start
# DTM18 (DTM9) the second is not looked at
kt '    for r in [Some(reviewer), second].into_iter().flatten() {' \
   '    for r in [Some(reviewer), second].into_iter().flatten().take(1) {' \
   two_review_from_the_start
# DTM19 (DTM9) the second takes the name of another seat
kt '    let mut free = nth.filter(|x| !taken.contains(x.as_str()));' \
   '    let mut free = nth.filter(|x| !taken.contains(x.as_str()) || taken.len() > 1);' \
   two_review_from_the_start
# DTM20 (DTM9) how many places the team needs leaves the second out
kt '    let reviews = crate::dev_flow_crew::REVIEWERS.iter();' \
   '    let reviews = crate::dev_flow_crew::REVIEWERS.iter().take(1);' \
   two_review_from_the_start
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_crew.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aibd --locked --lib dev_flow_team::tests::; }
# DTM21 (DNW78) one seat stands for both reviewers: the second is never opened
kc 'if fits && used.insert(s.to_owned()) {' 'if fits && (used.insert(s.to_owned()) || !s.is_empty()) {' \
   who_was_named_by_hand_is_known_by_its_brand
# DTM22 (DNW78) one put away stands for it still: nobody takes its tasks
kc 'row.is_some_and(|r| r.state != aib_store::ARCHIVED)' 'row.is_some()' \
   each_place_of_the_plan_is_its_own
# DTM23 (DNW78) one that waits for a place is said to run
kc 'Some(s) => self.places.idle(s).map_or(RUNNING, Idle::as_str),' \
   'Some(s) => self.places.idle(s).map_or(RUNNING, |_| RUNNING),' \
   each_place_of_the_plan_is_its_own
# DTM24 (DNW78) whoever writes a task of the team reviews for it
kc 'may.filter(|s| p.role == Role::Write || !writes.contains(s))' 'may.filter(|s| !s.is_empty())' \
   who_was_named_by_hand_is_known_by_its_brand
# DTM25 (DNW78) what another writes is given to a second one
kc 'Role::Write => has.is_empty(),' 'Role::Write => has.len() < REVIEWERS.len(),' \
   who_was_named_by_hand_is_known_by_its_brand
# DTM26 (DNW78) one with work left is said to be free to close
kc '            left = left || !db.done(i)?;' '            left = left && !db.done(i)?;' \
   who_was_named_by_hand_is_known_by_its_brand
# DTM27 (DNW78; review of 0009 L1) the seat AIB opened for the place is not known as its
kc 'p.seat = Some(seat);' 'let _ = seat;' \
   each_place_of_the_plan_is_its_own
# DTM28 (DNW78; review of 0009 L1) two alike have one key: the second is the first one's seat
kc '*nth += 1;' '*nth += 0;' \
   each_place_of_the_plan_is_its_own
# DTM29 (DNW78; review of 0009 L2) one put away is opened with its old key: AIB gives it back
kc 'p.key = None;' 'return Ok(());' \
   each_place_of_the_plan_is_its_own
# DTM30 (DNW78; review of 0009 L1) those named by hand are known by who was named first
kc '[Some(true), Some(false), None]' '[None::<bool>, None, None]' \
   who_was_named_by_hand_is_known_by_its_brand

ko() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_team_open.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aibd --locked --lib dev_flow_team_open::tests::; }
# DTO1 (DNW81) one opened is given no task: an AI with nothing to do
ko '        for item in t.left.iter().filter(|_| seat.is_some()) {' '        for item in t.left.iter().filter(|_| seat.is_some() && !made) {' \
   who_is_missing_is_opened_and_given_its_tasks
# DTO2 (DNW81) one there already with a task not given to it is left so
ko '        if seat.is_some() && left.is_empty() {' '        if seat.is_some() {' \
   who_is_missing_is_opened_and_given_its_tasks
# DTO3 (DNW81) a writer opens beside nobody's folder, not in a copy of its own
ko '            return Err(Refused::new(StatusCode::CONFLICT, NO_FOLDER, msg));' '            let _ = msg; return Ok(Ok(Some(v)));' \
   a_writer_has_a_copy_of_its_own_or_nobody_is_opened
# DTO4 (DNW81) why one did not open is not said
ko '                if !made {' '                if made {' \
   one_that_fails_is_said_and_holds_nobody
# DTO5 (DNW81) one that waits for a fingerprint is taken for open
ko '                let is = v["seat"]["seat_id"].as_str().filter(|_| status < 300);' '                let is = v["seat"]["seat_id"].as_str().or(Some("seat_x"));' \
   one_that_fails_is_said_and_holds_nobody
# DTO6 (DNW81) one whose persona is not made is opened as nobody
ko '    if persona.starts_with(crate::dev_flow_team::NEW_PREFIX) {' '    if persona.is_empty() {' \
   one_that_fails_is_said_and_holds_nobody

# DSM52 (afb95 5.2 N1) a brand aibd does not hear is asked
kd '    brand == "codex"' \
   '    brand == "codex-cli"' \
   a_brand_aibd_does_not_hear_is_not_asked
# DSM53 (aeb5c 5.2 N1) a seat the person was using is given the round's words
kd 's.state != aib_store::ARCHIVED && s.created_at < r.at => {' \
   's.state != aib_store::ARCHIVED && s.created_at.is_empty() => {' \
   a_seat_opened_before_the_round_is_not_its_reader

# DSM0 the control: a change to a comment only must leave every summary and team test green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DSM0 \
  --mark crates/aibd/src/dev_flow_summary.rs '/// The brands a round asked, as written.' \
  --sum 21 \
  --run 'test dev_flow_summary::tests::' \
  -- cargo test -p aibd --locked --lib dev_flow_summary::tests:: \
  --then --run 'test dev_flow_team::tests::' \
  -- cargo test -p aibd --locked --lib dev_flow_team::tests::
