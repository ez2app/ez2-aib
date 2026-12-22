#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 4.1, from the talk to a draft (乙段 4.1 做法 r3; 18992 r1/r2, aeb5c r1/r2/r3):
# crates/aibd/src/dev_flow_talk.rs and the rules of crates/aib-store/src/flow.rs it answers with
# (dev-flow.sqlite version 10). Each knife breaks one protection and must turn its own test red
# (scripts/knife.py: BITES only when the named test is among the failed); the DDR number in a
# test's comment is the test's. Run from the repo root. Picked up by the crate-knives job (job
# rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_talk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_talk::tests::; }
kf() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_talk::tests::; }
kw() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_brand.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_talk::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }

# DDR1 (DDR1) a project with a talk opens a second thread
kt '    if let Some(t) = db.talk(&project.id).map_err(read_failed)? {' \
   '    if let Some(t) = db.talk(&project.id).map_err(read_failed)?.filter(|_| false) {' \
   a_project_has_one_talk_and_its_first_seat_collects
# DDR2 (DDR1) two opens at once: the file writes a second talk for one project
kf '            if let Some(there) = talk_in(&tx, &t.project)? {' \
   '            if let Some(there) = talk_in(&tx, &t.project)?.filter(|_| false) {' \
   a_project_has_one_talk_and_its_first_seat_collects
# DDR3 (DDR2, aeb5c r2 L1) the collector's words in one language are not the glossary's
kt '        "ko" => INTRO_KO,' \
   '        "ko" => INTRO_ZH,' \
   the_collectors_first_words_are_the_glossarys_in_four_languages
# DDR4 (DDR3) the talk's acts and read run with the plugin off
kt '        gate(self.on, self.opened.clone())' \
   '        gate(self.on || true, self.opened.clone())' \
   the_plugin_off_answers_plugin_off_on_the_talks_acts_and_read
# DDR5 (DDR4, 18992 r1 M2) a collector no longer in the thread puts, and its quote is looked at
kt '    if talk.collector != me || !cx.member_now(&talk.thread_id, &me) {' \
   '    if talk.collector != me || { let _ = &cx; false } {' \
   only_the_collector_a_member_now_puts_and_before_any_quote
# DDR6 (DDR5, 18992 r1 M1) an AI's post, a user folder page's or a carried pairing's is quoted as
# the person's words
kt '    if !crate::threads::host_reads(&post) {' \
   '    if false && !crate::threads::host_reads(&post) {' \
   decided_takes_the_persons_own_words_only
# DDR7 (DDR5) a quote that is not in the post is taken
kt '    let Some(text) = post.body.as_deref().filter(|t| t.contains(quote)) else {' \
   '    let Some(text) = post.body.as_deref().filter(|_t| true) else {' \
   decided_takes_the_persons_own_words_only
# DDR8 (DDR5) a post of another thread is quoted
kt '    let here = |p: &MessageRow| p.thread_id == talk.thread_id && p.to_key == talk.thread_id;' \
   '    let here = |_p: &MessageRow| { let _ = talk; true };' \
   decided_takes_the_persons_own_words_only
# DDR9 (DDR5, 第 4 節) a quote of three characters is taken
kt '        let quote_ok = |q: &str| text_ok(q, QUOTE_MAX) && q.trim().chars().count() >= QUOTE_MIN;' \
   '        let quote_ok = |q: &str| text_ok(q, QUOTE_MAX) && q.trim().chars().count() >= 1;' \
   decided_takes_the_persons_own_words_only
# DDR10 (DDR6, aeb5c r1 L2) a question is settled
kt '    if state == POINT_DECIDED && quote_is_question(text, at, quote) {' \
   '    if false && state == POINT_DECIDED && quote_is_question(text, at, quote) {' \
   a_question_is_not_a_decision
# DDR11 (DDR7, aeb5c r1 M1) the same post and quote settled twice is two points
kf '                    o.id != row.id' \
   '                    false && o.id != row.id' \
   the_same_post_and_quote_is_one_point
# DDR12 (DDR8, 第 5 節) an AI settles its own idea
kt '    if source == SOURCE_AI && state == POINT_DECIDED && !agrees {' \
   '    if source == SOURCE_AI && state == POINT_DECIDED && (!agrees && false) {' \
   an_ai_idea_is_never_decided_but_the_page_agrees_at_its_rev
# DDR13 (DDR8) a rev is written on a rev that is not the one read
kf '                if now.rev != read {' \
   '                if false && now.rev != read {' \
   an_ai_idea_is_never_decided_but_the_page_agrees_at_its_rev
# DDR14 (DDR8) the page's 同意 makes a point that is not an AI's into one
kf '                if agrees && now.source != SOURCE_AI {' \
   '                if false && agrees && now.source != SOURCE_AI {' \
   an_ai_idea_is_never_decided_but_the_page_agrees_at_its_rev
# DDR15 (DDR9, aeb5c r2 L2) a seat writes the page's own row
kt '    if source == SOURCE_HUMAN_PAGE {' \
   '    if false && source == SOURCE_HUMAN_PAGE {' \
   the_page_writes_its_own_row_and_a_seat_does_not
# DDR16 (DDR9) a user folder page sends the talk's acts
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
   '            let talk_page_elsewhere = held_as_user_page(&page).await || page.carried;' \
   '            let talk_page_elsewhere = page.carried;' \
   --expect-fail the_page_writes_its_own_row_and_a_seat_does_not \
   -- cargo test -p aibd --locked --lib dev_flow_talk::tests::
# DDR17 (DDR10, 18992 r1 M2) the page names a collector that is not in the thread
kt '    if !cx.member_now(&talk.thread_id, &collector) {' \
   '    if false && !cx.member_now(&talk.thread_id, &collector) {' \
   the_collector_is_changed_by_the_page_to_a_member_only
# DDR18 (DDR11, 18992 r1 M2) a seat out of the thread reads the person's words
kt '            if !member {' \
   '            if false && !member {' \
   a_non_member_reads_lengths_and_hashes_only
# DDR19 (DDR11) a dgrs seat reads the owner's post with this machine's switch off
kt '                SOURCE_HUMAN_POST => post.is_some_and(|p| crate::threads::dgrs_reads(p, dgrs_on)),' \
   '                SOURCE_HUMAN_POST => post.is_some(),' \
   a_non_member_reads_lengths_and_hashes_only
# DDR20 (DDR12, aeb5c r1 M2) a point not in this version is in the draft
kt '        .filter(|p| p.state != POINT_NOT_THIS)' \
   '        .filter(|_p| true)' \
   a_draft_is_made_from_the_points_and_says_who_said_it
# DDR21 (DDR12, aeb5c r1 M2) an AI's idea nobody agreed to says the person agreed
kt '        if p.state == POINT_DECIDED && p.who == PERSON {' \
   '        if p.who == p.who {' \
   a_draft_is_made_from_the_points_and_says_who_said_it
# DDR22 (DDR13) a confirmed draft asks the window again
kt '    if d.lock.is_some() {' \
   '    if false && d.lock.is_some() {' \
   a_confirmed_draft_is_locked_once_and_a_new_make_is_the_next_version
# DDR23 (DDR13) an older version, or another hash, goes to the window
kt '    if !latest || d.sha256 != b.sha256 {' \
   '    if false && (!latest || d.sha256 != b.sha256) {' \
   a_confirmed_draft_is_locked_once_and_a_new_make_is_the_next_version
# DDR24 (DDR14, R24) the draft is locked with no owner's yes
kt '    if said != WindowSaid::Approved {' \
   '    if false && said != WindowSaid::Approved {' \
   the_confirm_asks_the_window_and_says_how_many_are_not_settled
# DDR25 (DDR14, aeb5c r1 L3) the window does not say how many are not settled
kt '        format!("還有 {open} 件沒定,沒定的也一起鎖住")' \
   '        format!("{open}")' \
   the_confirm_asks_the_window_and_says_how_many_are_not_settled
# DDR26 (DDR14, R24) 確認草稿 is not wired in owner_ok: its window is never asked
python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs \
   $'\n    crate::dev_flow_talk::OP_DRAFT_CONFIRM,' \
   $'\n    // crate::dev_flow_talk::OP_DRAFT_CONFIRM,' \
   --expect-fail the_confirm_asks_the_window_and_says_how_many_are_not_settled \
   -- cargo test -p aibd --locked --lib dev_flow_talk::tests::
# DDR27 (DDR15, afb95 L1's table) a seat may confirm a draft
kt '        TalkAct::DraftConfirm => WhoMay::PageOnly,' \
   '        TalkAct::DraftConfirm => WhoMay::PageAndSeat,' \
   a_seat_never_opens_names_makes_or_confirms
# DDR28 (DDR16, R29) a key no act takes passes as another shape, not unknown_field
python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs \
   '        if e.to_string().starts_with("unknown field") {' \
   '        if false && e.to_string().starts_with("unknown field") {' \
   --expect-fail a_key_no_act_takes_is_refused_and_the_doc_lists_what_is_taken \
   -- cargo test -p aibd --locked --lib dev_flow_talk::tests::
# DDR29 (DDR17, R32) a draft's event carries its rows
python3 -I scripts/knife.py crates/aibd/src/dev_flow.rs \
   '        "draft_id": d.id,' \
   '        "draft_id": d.id, "rows": d.rows_json,' \
   --expect-fail the_draft_events_carry_ids_version_and_hash_only \
   -- cargo test -p aibd --locked --lib dev_flow_talk::tests::
# DDR30 (DDR17) a made draft writes no event
kt '        journal_new(&db, cx.store, FlowTable::Drafts, &d.id);' \
   '        let _ = (&db, &d.id);' \
   the_draft_events_carry_ids_version_and_hash_only
# DDR31 (DDR18, R2 R15) the talk page reads on a timer
python3 -I scripts/knife.py apps/web/dist/dev-flow-talk.js \
   "  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   "  setInterval(load, 5000); document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });" \
   --expect-fail the_talk_page_listens_to_events_and_never_polls \
   -- cargo test -p aibd --locked --lib dev_flow_talk::tests::
# DDR32 (DDR18) the flow page does not hand the stream's blocks on: the talk would need its own
python3 -I scripts/knife.py apps/web/dist/dev-flow.js \
   "          document.dispatchEvent(new CustomEvent('dfw:event', { detail: blk })); // 討論只聽這裡轉的,不另接串流" \
   "          // 討論只聽這裡轉的,不另接串流" \
   --expect-fail the_talk_page_listens_to_events_and_never_polls \
   -- cargo test -p aibd --locked --lib dev_flow_talk::tests::
# DDR33 (DS1) a version 6 file is not brought to the drafts version
ks '    if from < V_DRAFTS {' \
   '    if from < 6 {' \
   a_version_6_file_comes_to_the_drafts_version_with_its_rows
# DDR34 (DS2) a point's rev is replaced, not only added (two lines, $'…': the key alone is
# proposals' too since the 3.3.5 merge; verified by hand)
ks $'        cols: POINT_COLS,\n        key: "id = NEW.id AND rev = NEW.rev",' \
   $'        cols: POINT_COLS,\n        key: "0",' \
   talk_points_and_drafts_are_only_added_and_a_draft_locks_once
# DDR35 (DS2) the file locks a draft twice
ks '            if d.lock.is_some() {' \
   '            if false && d.lock.is_some() {' \
   talk_points_and_drafts_are_only_added_and_a_draft_locks_once
# DDR36 (DDR19, 18992 r1 M2) a dgrs collector quotes a post it cannot read
kt '        if s.dgrs && !crate::threads::dgrs_reads(&post, cx.dgrs_on) {' \
   '        if false && s.dgrs && !crate::threads::dgrs_reads(&post, cx.dgrs_on) {' \
   a_dgrs_collector_quotes_only_a_post_it_reads
# DDR37 (DDR20, afb95 r1 M1) a seat changes or drops a row the person wrote last
kf '                if from_seat && now.who == PERSON {' \
   '                if false && from_seat && now.who == PERSON {' \
   a_seat_never_changes_a_row_the_person_wrote
# DDR38 (DDR20, afb95 r1 M1, the other way) the check takes in every row: the collector's own too
kf '                if from_seat && now.who == PERSON {' \
   '                if from_seat {' \
   a_seat_never_changes_a_row_the_person_wrote
# DDR39 (DDR21, afb95 r1 L1) a quote cut inside a sentence is taken
kt '    starts && ends' \
   '    true || (starts && ends)' \
   a_quote_is_whole_sentences_not_a_piece
# DDR40 (DDR21, afb95 r1 N1; aeb5c r2 L2) the question is read where the quote's words first
# appear, not where it stands (the marks still checked)
kt '    if state == POINT_DECIDED && quote_is_question(text, at, quote) {' \
   '    if state == POINT_DECIDED && quote_is_question(text, text.find(quote).unwrap_or(at), quote) {' \
   a_quote_is_whole_sentences_not_a_piece
# DDR41 (DDR8, aeb5c 4.1 r1 L1) an AI's idea the person agreed to says the person said it
kt '            return "ai_agreed";' \
   '            return "you";' \
   an_ai_idea_is_never_decided_but_the_page_agrees_at_its_rev
# DDR42 (DDR21, aeb5c r2 L1) a quote starts after 、 ; ；, a list's later item without its 不做
kt '    let starts = before.is_empty() || before.ends_with(QUOTE_STARTS);' \
   '    let starts = before.is_empty() || before.ends_with(QUOTE_EDGES);' \
   a_quote_is_whole_sentences_not_a_piece
# DDR43 (DDR22, 18992 r1 L1) a point written is no event: the page may read before it is there
kt '        journal_new(&db, cx.store, FlowTable::PointPuts, &put_id);' \
   '        let _ = (&db, &put_id);' \
   a_point_written_is_an_event_with_ids_and_rev_only
# DDR44 (DDR23, 18992 r1 L2) two talk opens of one project run at once: two threads
kt '    let _held = gate.lock().await;' \
   '    let _held = &gate;' \
   two_opens_at_once_open_one_thread
# DDR45 (DDR24, 18992 r1 N2) a draft whose rows do not read goes to the window as 0 left
kt '    let Some(left) = open_left(&d.rows_json) else {' \
   '    let Some(left) = open_left(&d.rows_json).or(Some(0)) else {' \
   a_draft_that_does_not_read_asks_no_window

# DDR46 (DDR2) the collector's words are posted with the blank where the project's id goes: it has
# read what to do and cannot do it (Andy's walk, 2026-12-23)
kt '    intro_text(lang).replace(INTRO_PROJECT, project)' \
   '    intro_text(lang).replace(INTRO_PROJECT, INTRO_PROJECT.trim_end_matches(project))' \
   the_collectors_first_words_are_the_glossarys_in_four_languages
# DDR47 (DDR25) a seat with no tool of the flow is said to collect
kw ' && has_flow_tool(&m.provider)' \
   ' && !has_flow_tool("")' \
   a_collector_can_collect_and_is_told_the_project
# DDR48 (DDR25) a seat of a mode with no token of the flow is said to collect
kw '    crate::dev_flow_read::flow_mode_may(m.mode.as_deref())' \
   '    crate::dev_flow_read::flow_mode_may(m.mode.as_deref().and(Some("work")))' \
   a_collector_can_collect_and_is_told_the_project
# DDR49 (DDR25) one that cannot is named all the same: its points never come
kt '    if cannot_work(cx.store, &b.seat) {' \
   '    if cannot_work(cx.store, &b.seat) && b.seat.is_empty() {' \
   a_collector_can_collect_and_is_told_the_project
# DDR52 (DDR25) a talk opens with nobody to collect, and says nothing
kt '    if !b.no_collector && b' \
   '    if !b.no_collector && b.project.is_empty() && b' \
   a_collector_can_collect_and_is_told_the_project
# DDR50 (DDR25) the one named is not told: it does not know it collects
kt '        *tell = Some(intro);' \
   '        *tell = Some(intro).filter(|i| i.seat.is_empty());' \
   a_collector_can_collect_and_is_told_the_project
# DDR51 (DDR12) a sentence ends at the dot of add.mjs
kt "is_none_or(|(_, n)| n.is_whitespace() || !n.is_ascii())" \
   "is_none_or(|(_, n)| n.is_whitespace() || !n.is_ascii() || c == '.')" \
   a_draft_is_made_from_the_points_and_says_who_said_it

# DDR0 the control: a change to a comment only must leave every dev_flow_talk test green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DDR0 \
  --mark crates/aibd/src/dev_flow_talk.rs '/// The collector'\''s fixed words in `lang` (one of [`LANGS`]; anything else: zh-TW, the original).' \
  --run 'test dev_flow_talk::tests::=25' \
  -- cargo test -p aibd --locked --lib dev_flow_talk::tests::
