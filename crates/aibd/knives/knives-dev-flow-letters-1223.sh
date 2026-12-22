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
   '                Letter::Failed(_) => return Next::Went,' \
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
kd '                Letter::There { .. } => return Next::Went,' \
   '                Letter::There { .. } if !by_person => return Next::Went, Letter::There { .. } => last = "x",' \
   a_letter_the_seat_could_not_be_given_did_not_go
# DLT19 (DNW68) one that waits for its seat is said to have reached it
kd '                        n.queued += 1;' '                        n.queued += 0;' \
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

# DLT0 the control: a change to a comment only must leave the tests green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DLT0 \
  --mark crates/aibd/src/dev_flow_desk.rs '/// second try changes that.' \
  --run 'test dev_flow_api::tests::made::=12' \
  -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::
