#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.4.5 B, the letters of a task a breakdown made, and the ones that did not go
# (2026-12-23: a writer opened and named was never told, for its task's id was not one an item
# added by hand has). What goes in the flow's voice stays of a fixed shape. Each knife breaks one
# protection and must turn its own test red. Run from the repo root.
set -euo pipefail
umask 022
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_resume.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib "$4"; }
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_split.rs "$1" "$2" \
         --expect-fail a_note_goes_only_with_ids_of_its_shape \
         -- cargo test -p aibd --locked --lib dev_flow_resume::tests::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_desk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_steps::tests::; }
kp() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_seats.rs "$1" "$2" \
         --expect-fail a_seat_that_does_not_begin_is_said \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::; }
kw() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_waiting.rs "$1" "$2" \
         --expect-fail a_seat_that_does_not_begin_is_said \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::; }
kt2() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::; }
kc() { python3 -I scripts/knife.py crates/aib-store/src/flow/calls.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::; }

# DLT1 (DNW60) the id a breakdown gives its tasks is no id: their writer is never told
kr ' || crate::dev_flow_split::made_id_ok(id)' ' || (id.is_empty() && crate::dev_flow_split::made_id_ok(id))' \
   a_task_a_breakdown_made_has_every_letter dev_flow_api::tests::made::
# DLT2 (DNW61) and its writer, cut off, gets no note when it is called back
kr '    note_id_ok(id, crate::dev_flow_api::ITEM_ID_PREFIX) ||' '    note_id_ok(id, crate::dev_flow_api::ITEM_ID_PREFIX) && !id.is_empty() || id.is_empty() &&' \
   a_task_a_breakdown_made_is_called_back dev_flow_api::tests::made::
# DLT3 any words at all are an id: another's words go in the flow's voice
kr '    item_id_ok(item)' '    (item_id_ok(item) || !item.is_empty())' \
   a_note_goes_only_with_ids_of_its_shape dev_flow_resume::tests::
# DLT4 a breakdown's own part may be of any length
ks '    hex.len() == BREAKDOWN_ID_HEX' '    !hex.is_empty()'
# DLT5 and of any letters
ks '        && hex.bytes().all(low)' '        && (hex.bytes().all(low) || true)'
# DLT6 the number may be more than a breakdown holds
ks '(1..=ITEMS_MAX).contains(&x)' '(1..=usize::MAX).contains(&x)'
# DLT7 the number may be written another way (01, +1)
ks '.filter(|x| x.to_string() == n)' '.filter(|_| !n.is_empty())'
# DLT8 (DNW62) a letter refused is in the log alone: the page says nothing
kd '                    self.untold(&row, Some(code));' '                    let _ = code;' \
   a_letter_that_did_not_go_is_said_and_sent_once
# DLT9 (DNW64) an id of no letter's shape is in the log alone
kd '                self.untold(&row, Some(NOT_A_LETTER));' '                let _ = NOT_A_LETTER;' \
   an_id_that_is_no_letters_is_said_and_not_sent
# DLT10 (DNW62) one that went after all is still said not to have gone
kd $'                    self.stuck_on(seat, None);\n                    self.untold(&row, None);' \
   $'                    self.stuck_on(seat, None);\n                    self.untold(&row, Some("x"));' \
   a_letter_that_did_not_go_is_said_and_sent_once
# DLT11 (DNW62) the person's 再叫一次 tells a seat with the plugin off
ka $'fn call_again_answer(cx: &Cx<\'_>, body: &Value) -> Said {\n    cx.db()?;' \
   $'fn call_again_answer(cx: &Cx<\'_>, body: &Value) -> Said {\n    let _ = cx.db();' \
   a_letter_that_did_not_go_is_said_and_sent_once
# DLT12 (DNW62) and sends nothing
ka '    let told = desk.tell(&b.seat, true).map_err(read_failed)?;' '    let told = desk.tell("", true).map_err(read_failed)?;' \
   a_letter_that_did_not_go_is_said_and_sent_once
# DLT13 (DNW62) a call taken back is still said not told
kc 'WHERE c.id = ?1 AND {CALL_IS_ON}"' "WHERE c.id = ?1 AND (c.state = 'on' OR {CALL_IS_ON})\"" \
   a_letter_that_did_not_go_is_said_and_sent_once
# DLT14 (DNW67) a letter that stayed failed is taken for one that went
kt '    if item.get("failed").and_then(Value::as_bool) == Some(true) {' \
   '    if item.get("failed").and_then(Value::as_bool) == Some(false) {' \
   what_became_of_a_letter_is_read_off_its_row
# DLT15 (DNW67) the same at the desk: its task leaves 等你 and nobody told the seat
kd '                Letter::Failed(code) => last = why_of(&code),' \
   '                Letter::Failed(_) => return Next::Went { waits: false },' \
   a_letter_the_seat_could_not_be_given_did_not_go
# DLT16 (DNW67) AIB sends one more at every look, without end
kd '                    let by_itself = n < TRIES_BY_ITSELF && last != NOT_KNOWN;' \
   '                    let by_itself = n < TRIES_MAX && last != NOT_KNOWN;' \
   a_letter_the_seat_could_not_be_given_did_not_go
# DLT17 (DNW68) not known whether the seat got it, and it gets another
kd '                    let by_itself = n < TRIES_BY_ITSELF && last != NOT_KNOWN;' \
   '                    let by_itself = n < TRIES_BY_ITSELF;' \
   what_is_not_known_is_not_sent_again_and_a_press_says_what_it_did
# DLT18 (DNW67) the person presses, and one that went goes again
kd '                Letter::There { .. } => return Next::Went { waits: false },' \
   '                Letter::There { .. } if !by_person => return Next::Went { waits: false }, Letter::There { .. } => last = "x",' \
   a_letter_the_seat_could_not_be_given_did_not_go
# DLT19 (DNW68) one that waits for its seat is said to have reached it
kd '                    n.queued += usize::from(self.call.letter(&key) == Letter::Waits);' '                    n.queued += 0;' \
   what_is_not_known_is_not_sent_again_and_a_press_says_what_it_did
# DLT20 (DNW69) switched on again, what lay there goes at once
kc '        let Some(off) = last.filter(|r| r.why == CALL_WHY_PLUGIN_OFF) else {' \
   '        let Some(off) = last.filter(|r| r.why == CALL_WHY_PLUGIN_OFF && r.id.is_empty()) else {' \
   what_lay_while_the_plugin_was_off_waits_for_the_person
# DLT21 (DNW69) it waits, but any start sends it
kd '        if row.why == CALL_WHY_WAS_OFF {' '        if row.why == CALL_WHY_WAS_OFF && row.id.is_empty() {' \
   what_lay_while_the_plugin_was_off_waits_for_the_person
# DLT22 (DNW69) and the seat's own start is taken for the person's word
kd '        if let Some(why) = kept.get(key) {' '        if let Some(why) = kept.get(key).filter(|w| w.is_empty()) {' \
   what_lay_while_the_plugin_was_off_waits_for_the_person
# DLT23 (DNW70) a new version sets every old project to work
kd '        (Some(at), Some(now)) => now - at > after,' '        (Some(at), Some(now)) => now - at > after && at < 0,' \
   an_old_projects_letter_waits_for_the_person
# DLT24 (DNW70) opened anew by a start, an old call is a new one once anything there moves
kd $'            CALL_WHY_OLD\n        } else {' $'            CALL_WHY_TURN\n        } else {' \
   an_old_projects_letter_waits_for_the_person
# DLT25 (DNW69) held, the person's press sends nothing either
kd '            let held = if by_person {' '            let held = if by_person && seat.is_empty() {' \
   what_lay_while_the_plugin_was_off_waits_for_the_person
# DLT26 (DNW65) a seat with nothing to hand its work in with is named all the same
ka '    if crate::dev_flow_brand::cannot_work(store, seat) {' \
   '    if crate::dev_flow_brand::cannot_work(store, seat) && seat.is_empty() {' \
   a_seat_with_no_tool_of_the_flow_is_named_for_nothing
# DLT27 (DNW66) one that waits for a place is taken for one that has begun
kp '        if self.queued.contains(seat) {' '        if self.queued.contains(seat) && seat.is_empty() {'
# DLT28 (DNW66) one that is stopped is said nothing of
kp '        (!self.up.contains(seat)).then_some(Idle::Stopped)' '        (!self.up.contains(seat) && seat.is_empty()).then_some(Idle::Stopped)'
# DLT29 (DNW66) nor does its own row say so
kp '            v.insert("idle".to_owned(), json!(i.as_str()));' '            let _ = i.as_str();'
# DLT30 (DNW66) one that was not told is on the list twice
kw '        if said.contains(&seat) {' '        if said.contains(&seat) && seat.is_empty() {'
# DLT31 (DNW74) a letter waits for its seat, and the seat's start sends another
kd '                } else if c.how == CALL_LETTER && self.goes_with(&c, live.as_deref()) {' \
   '                } else if c.how == CALL_LETTER && c.id.is_empty() {' \
   a_seat_that_starts_is_told_once
# DLT32 (DNW74) what the seat had before it stopped is taken for told: it sits there
kd 'live.is_some() && session.as_deref() == live,' 'live.is_some() || session.as_deref() == live,' \
   a_seat_that_starts_is_told_once
# DLT33 (DNW67) one written and not confirmed is taken for one that waits: nobody writes it again
kt '    if crate::seat_send::waits_to_be_written(row) {' \
   '    if item.get("status").and_then(Value::as_str) == Some("queued") {' \
   what_became_of_a_letter_is_read_off_its_row
# DLT34 (DNW74) told again, it looks like new work
kd '        text.push_str(AGAIN_WORDS);' '        let _ = AGAIN_WORDS;' \
   a_seat_that_starts_is_told_once
# DLT35 (DNW75) a letter that waited is written though its task is another's now
kd '            Ok(None) => return false,' '            Ok(None) => {}' \
   a_letter_that_waited_is_let_go_when_its_task_is_anothers
# DLT36 (DNW75) let go by the person, the one that failed reaches the seat a second time
kd '            .any(|l| matches!(l, Letter::There { .. }))' '            .any(|l| matches!(l, Letter::Unread))' \
   a_letter_that_waited_is_let_go_when_its_task_is_anothers
# DLT37 (DNW76) what the person brings back is no move: its writer is not told
kc 'SELECT MAX(at) FROM defers WHERE item {of}' "SELECT MAX(at) FROM defers WHERE at = '' AND item {of}" \
   what_the_person_brings_back_after_days_is_told
# DLT38 (DNW72) the second of two reviewers is turned away
kt2 '        Ok(by_another.then_some(if plan { ReviewOf::Plan } else { ReviewOf::Done }))' \
   '        Ok((by_another && plan && !plan).then_some(ReviewOf::Plan))' \
   a_review_that_comes_after_the_task_went_back_is_kept
# DLT39 (DNW72) and one seat may say it without end
kt2 '            if who == Some(seat) {' '            if who == Some(seat) && seat.is_empty() {' \
   a_review_that_comes_after_the_task_went_back_is_kept
# DLT40 (DNW72) two at once count as sent back twice
kt2 '            if about.is_some() && !said.insert((about.clone(), n)) {' \
   '            if about.is_none() && !said.insert((about.clone(), n)) {' \
   a_review_that_comes_after_the_task_went_back_is_kept
# DLT41 (DNW72) its writer is not told there is another
kt2 '                self.call.note(to, &text, &key);' '                let _ = (to, &text, &key);' \
   a_review_that_comes_after_the_task_went_back_is_kept

# DLT42 (DNW66) a start leaves every seat stopped, and each old project is on 等你 for it
kw '        if !old(&c.at) || !old(moved.as_deref().unwrap_or(&c.at)) {' '        if !old(&c.at) || moved.is_some() || moved.is_none() {'

kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_now.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::waiting::; }
kl() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_talk.rs "$1" "$2" \
         --expect-fail who_collects_is_told_so_in_every_call_there \
         -- cargo test -p aibd --locked --lib dev_flow_talk::tests::; }
# DLT43 (WTG1) accepted before it is merged, nobody says its files are in its writer's copy
kn '        Ok(Some(by))' '        Ok((!self.db.done(id)?).then_some(by))' \
   a_passed_task_waits_to_be_accepted_and_merged_until_each_is_done
# DLT44 (WTG1) 驗收 stands before 合回: pressed in that order, the work is left behind
python3 -I scripts/knife.py crates/aibd/src/dev_flow_waiting.rs \
   '            accepts.push(one(ACCEPT, AT_DEV, &item.id, Some(step.at)));' \
   '            out.push(one(ACCEPT, AT_DEV, &item.id, Some(step.at)));' \
   --expect-fail a_passed_task_waits_to_be_accepted_and_merged_until_each_is_done \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::waiting::
# DLT54 (WTG30) 驗收 is asked for while a review of another task of the small item is out: refused
python3 -I scripts/knife.py crates/aibd/src/dev_flow_waiting.rs \
   '    Ok(crate::dev_flow_api::not_waiting(db, item, gate, false)?.is_none())' \
   '    crate::dev_flow_api::not_waiting(db, item, gate, false).map(|_| true)' \
   --expect-fail a_task_is_accepted_once_the_reviews_of_its_small_item_are_in \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::waiting::
# DLT51 (WTG9) 合回 is asked for on top of work sent back: the press is refused
kn '                if open.iter().any(|(t, w, a)| t != id && *w == by && *a <= at) {' \
   '                if open.iter().any(|(t, w, a)| t != id && *a <= at && w.is_empty()) {' \
   a_merge_that_would_bring_work_sent_back_is_not_asked_for
# DLT52 (WTG9) another seat's work not passed keeps this one's 合回 away
kn '                if open.iter().any(|(t, w, a)| t != id && *w == by && *a <= at) {' \
   '                if open.iter().any(|(t, w, a)| t != id && (*w == by || *a <= at) && !w.is_empty()) {' \
   a_merge_that_would_bring_work_sent_back_is_not_asked_for
# DLT53 (WTG10) accepted and never to be merged here: 等你 has a line nothing ends
kn '                        if !never || !self.db.done(id)? {' '                        if !never || !id.is_empty() {' \
   work_accepted_and_never_to_be_merged_here_is_not_asked_for
# DLT45 the 回頭看 names an act no AI has a tool of
python3 -I scripts/knife.py crates/aibd/src/dev_flow_lookback.rs \
   '用 dev_flow 工具 do=lookback 交回頭看單' '交回頭看單 {SUBMIT}' \
   --expect-fail no_words_to_a_seat_name_an_act_it_has_no_tool_of \
   -- cargo test -p aibd --locked --lib dev_flow_tool::tests::
# DLT46 another member of the talk is told that it collects
kl '    let Some(t) = db.talk_in_thread(thread)?.filter(|t| t.collector == me) else {' \
   '    let Some(t) = db.talk_in_thread(thread)? else {'
# DLT47 a talk opened for the person to write the points has its first member told to collect
kl '    Ok(asked.then(|| collect_words(&t.project)))' \
   '    let _ = asked; Ok(Some(collect_words(&t.project)))'
# DLT48 (DNW79) a task whose AI ended its turn is said to be worked
kp2() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_seats.rs "$1" "$2" \
         --expect-fail a_task_nobody_works_on_is_not_said_to_be_worked \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::; }
kp2 '            if state == TaskState::Working && self.places.rests(seat) {' \
    '            if state == TaskState::Unknown && self.places.rests(seat) {'
# DLT49 (DNW80) a 怎麼試 nobody confirmed is on no list
kw2() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_waiting.rs "$1" "$2" \
         --expect-fail a_breakdown_not_confirmed_waits_for_the_person \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::; }
kw2 '    out.extend(to_confirm(r, p, rows)?);' '    let _ = to_confirm(r, p, rows)?;'
# DLT50 (DNW80) every old project is on 等你 for it, work begun long ago or not
kw2 '    if r.places.read() && v.started && moved.as_deref().is_none_or(old) && old(&b.at) {' \
    '    if r.places.read() && v.started && moved.is_none() && moved.is_some() && old(&b.at) {'

# DLT0 the control: a change to a comment only must leave the tests green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DLT0 \
  --mark crates/aibd/src/dev_flow_desk.rs '/// second try changes that.' \
  --run 'test dev_flow_api::tests::made::=19' \
  -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::
