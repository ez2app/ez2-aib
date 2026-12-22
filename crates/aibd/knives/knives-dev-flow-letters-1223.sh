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
kd '                    self.untold(&row, None);' '                    self.untold(&row, Some("x"));' \
   a_letter_that_did_not_go_is_said_and_sent_once
# DLT11 (DNW62) the person's 再叫一次 tells a seat with the plugin off
ka $'fn call_again_answer(cx: &Cx<\'_>, body: &Value) -> Said {\n    cx.db()?;' \
   $'fn call_again_answer(cx: &Cx<\'_>, body: &Value) -> Said {\n    let _ = cx.db();' \
   a_letter_that_did_not_go_is_said_and_sent_once
# DLT12 (DNW62) and sends nothing
ka '    let sent = desk.send_due(&b.seat).map_err(read_failed)?;' '    let sent = desk.send_due("").map_err(read_failed)?;' \
   a_letter_that_did_not_go_is_said_and_sent_once
# DLT13 (DNW62) a call taken back is still said not told
kc 'WHERE c.id = ?1 AND {CALL_IS_ON}"' "WHERE c.id = ?1 AND (c.state = 'on' OR {CALL_IS_ON})\"" \
   a_letter_that_did_not_go_is_said_and_sent_once

# DLT0 the control: a change to a comment only must leave the tests green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DLT0 \
  --mark crates/aibd/src/dev_flow_desk.rs '/// second try changes that.' \
  --run 'test dev_flow_api::tests::made::=7' \
  -- cargo test -p aibd --locked --lib dev_flow_api::tests::made::
