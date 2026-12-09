#!/usr/bin/env bash
# aib-knives: os=unix
# NQ1–NQ38 (5b560 12-08 浮動訊息, aibd side): the page names a seat's own next step by hash; aibd
# reads the line now and sends it once, never a changed, busy / decide, old or person step.
# Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
un() { python3 -I scripts/knife.py crates/aibd/src/seat_next_send.rs "$1" "$2" \
  --expect-fail "seat_next_send::tests::$3" \
  -- cargo test -p aibd --locked --lib "seat_next_send::tests::$3"; }
e2() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_sends_a_seats_own_next_step_once_and_never_a_changed_busy_or_person_one \
  -- cargo test -p aibd --locked --test seat_next_send the_page_sends_a_seats_own_next_step_once_and_never_a_changed_busy_or_person_one; }
e3() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_limit_is_off_by_default_five_holds_the_sixth_and_a_change_is_in_force_at_once \
  -- cargo test -p aibd --locked --test seat_next_auto_limit the_limit_is_off_by_default_five_holds_the_sixth_and_a_change_is_in_force_at_once; }
# NQ1 the hash is not compared (a newer step than the one shown is sent)
un '    if crate::seat_now::sha(next) != next_sha256 {' \
   '    if crate::seat_now::sha(next) != next_sha256 && false {' \
   the_step_the_page_saw_is_the_step_sent
# NQ2 a busy seat (it moved on) gets its old step
un '    if matches!(n.state, "busy" | "decide") {' \
   '    if matches!(n.state, "decide") {' \
   a_seat_that_moved_on_or_waits_for_the_person_gets_nothing
# NQ3 a seat that waits for the person gets its step
un '    if matches!(n.state, "busy" | "decide") {' \
   '    if matches!(n.state, "busy") {' \
   a_seat_that_moved_on_or_waits_for_the_person_gets_nothing
# NQ4 an old step is sent
un '    let fresh = crate::revive::unix_of(&n.updated_at).is_some_and(|w| now_unix - w <= FRESH_S);' \
   '    let fresh = crate::revive::unix_of(&n.updated_at).is_some_and(|w| now_unix - w <= FRESH_S) || true;' \
   an_old_step_is_not_sent
# NQ5 a step for the person is sent
un '    if needs_person(next) {' \
   '    if needs_person(next) && false {' \
   a_step_for_the_person_stays_on_the_card
# NQ6 only the store's person words count (使用者 / 主人 / 密碼 … go through)
un '        .chain(PERSON_EXTRA.iter())' \
   '        .chain(PERSON_EXTRA.iter().take(0))' \
   a_step_for_the_person_stays_on_the_card
# NQ7 the key is the seat's only: a second step answers the first message. The time goes too
# (written.min(0): still used, always 0): with it kept, a runner slow enough that step 2 is
# written in another second gets a new key anyway and the knife misses (#975 Linux 4/4, 9ad07)
e2 crates/aibd/src/seat_next_send.rs \
   '    let key = format!("next:{seat_id}:{next_sha256}:{written}");' \
   '    let key = format!("next:{seat_id}:{}:{}", next_sha256.len(), written.min(0));'
# NQ8 a field more is taken
e2 crates/aibd/src/seat_next_send.rs \
   '            .all(|k| matches!(k.as_str(), "type" | "seat_id" | "next_sha256"))' \
   '            .all(|k| matches!(k.as_str(), "type" | "seat_id" | "next_sha256" | "text"))'
# NQ9 the page is not told the act is there (it never counts down)
e2 crates/aibd/src/seat_input.rs \
   '    crate::seat_next_send::KIND,' \
   '    crate::seat_clear::KIND,'
# NQ10 the status line does not take `next`
e2 crates/aibd/src/seat_now.rs \
   '            "type" | "item" | "done" | "total" | "state" | "track" | "why" | "idea" | "next"' \
   '            "type" | "item" | "done" | "total" | "state" | "track" | "why" | "idea"'
# NQ11–NQ14 (aeb5c REVIEW-nextsend-a65e23253d M1 L1 N3)
# NQ11 a user folder page (it holds the hash: {len, sha256}) sends
e2 crates/aibd/src/seat_next_send.rs \
   '    if crate::seat_input::held_as_user_page(&page).await {' \
   '    if false && crate::seat_input::held_as_user_page(&page).await {'
# NQ12 a pairing carried over an update sends
cr() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_pairing_carried_over_an_update_sends_no_next_step \
  -- cargo test -p aibd --locked --test seat_next_send a_pairing_carried_over_an_update_sends_no_next_step; }
cr crates/aibd/src/seat_next_send.rs \
   '    if page.carried {' \
   '    if false && page.carried {'
# NQ13 the seat's own step goes back in the 自動推進's voice (a work order, Lead)
e2 crates/aibd/src/seat_send.rs \
   '    voice_send(st, Voice::Next, seat_id, text, send_key, seat_id).await' \
   '    voice_send(st, Voice::Drive, seat_id, text, send_key, seat_id).await'
# NQ14 the same words written again later answer the first message (never sent again)
e2 crates/aibd/src/seat_next_send.rs \
   '    let key = format!("next:{seat_id}:{next_sha256}:{written}");' \
   '    let key = format!("next:{seat_id}:{next_sha256}:{}", written * 0);'
# NQ15 (39ac5 12-08) the board does not say a step is the person's (the page counts down for nothing)
e2 crates/aibd/src/seat_now.rs \
   '        now["next_person"] = json!(crate::seat_next_send::needs_person(t));' \
   '        now["next_person"] = json!(crate::seat_next_send::needs_person(t) && false);'
# NQ16 (aeb5c REVIEW-pr947 L1, its K3): a step queued during a turn is redelivered in its own voice
rq() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_step_sent_during_a_turn_is_written_after_it_in_its_own_voice \
  -- cargo test -p aibd --locked --test seat_next_send a_step_sent_during_a_turn_is_written_after_it_in_its_own_voice; }
# NQ16 the queued step is written in the 自動推進's voice
rq crates/aibd/src/seat_send.rs \
   '            next_line(&text)' \
   '            system_line(&text)'
# (aeb5c K4, `|| by_next` taken out of redeliver's judge, is not a knife here: for a safe / work seat
#  the seat-letter rule with no sender mode answers the same as the origin seat's rule; they differ only
#  for a dgrs seat with the machine's dgrs switch on — a test of its own process, not in this file)
# NQ17 (afb95 REVIEW-pr947 L1) a seat token reaches seat_next_send (the boundary the integration test asserts)
e2 crates/aibd/src/seat_input.rs \
   "            // N-now: by \`type\` (b4297 05:24 split); anything else stays seat_send's answer" \
   "            if body.get(\"type\").and_then(Value::as_str) == Some(crate::seat_next_send::KIND) { let s = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or(\"\").to_owned(); let _ = crate::seat_next_send::send(&st, &s(\"seat_id\"), &s(\"next_sha256\"), i64::MAX).await; return Json(serde_json::json!({\"sent\": true})).into_response(); }"
# NQ18 (L2) no limit: the 6th in a row is sent
e3 crates/aibd/src/seat_next_send.rs \
   '    if auto_held(seat_id) {' \
   '    if auto_held(seat_id) && false {'
# NQ19 (L2) a person typing does not reset the row
e3 crates/aibd/src/seat_send.rs \
   '    crate::seat_next_send::person_spoke(seat);' \
   '    crate::seat_next_send::person_spoke("");'
# NQ20 (L2) the same step answered again (a second tab) counts as one more
e3 crates/aibd/src/seat_next_send.rs \
   '            if !s.again {' \
   '            if !s.again || true {'
# NQ21 (L2) the board does not say the card is held (the page counts down for nothing)
e3 crates/aibd/src/seat_now.rs \
   '        now["next_auto_held"] = json!(crate::seat_next_send::auto_held(seat_id));' \
   '        now["next_auto_held"] = json!(crate::seat_next_send::auto_held(seat_id) && false);'
# NQ22 (L2) one more than 5 in a row
un '        limit != 0 && self.runs(seat) >= limit' \
   '        limit != 0 && self.runs(seat) > limit' \
   five_in_a_row_then_held_until_a_person_types
# NQ23 (L2) a held seat refuses a second tab of a step already sent (it should answer it again)
e3 crates/aibd/src/seat_next_send.rs \
   '            Some(s) => Sent::Done(s),' \
   '            Some(_) => Sent::Refused("next_auto_limit"),'
# NQ24–NQ31 (Andy 12-08 16:5x): next_auto_limit, the whole machine's, 0 = off (the default)
# NQ24 off still holds (unit: 0 never held)
un '        limit != 0 && self.runs(seat) >= limit' \
   '        (limit != 0 || true) && self.runs(seat) >= limit' \
   off_is_never_held_and_a_limit_holds_at_its_number
# NQ25 off still holds (end to end: eight in a row with the limit off)
e3 crates/aibd/src/seat_next_send.rs \
   '        limit != 0 && self.runs(seat) >= limit' \
   '        (limit != 0 || true) && self.runs(seat) >= limit'
# NQ26 on never holds
e3 crates/aibd/src/seat_next_send.rs \
   '        limit != 0 && self.runs(seat) >= limit' \
   '        limit != 0 && self.runs(seat) >= limit && false'
# NQ27 a new value waits for a restart (the page's set is not in force at once)
e3 crates/aibd/src/seat_next_send.rs \
   '    crate::seat_next_send::set_limit(n);' \
   '    crate::seat_next_send::set_limit(limit());'
# NQ28 a restarted aibd does not read the limit kept in its data folder
e3 crates/aibd/src/server.rs \
   '    crate::seat_next_send::load_limit(&cfg.data_dir);' \
   '    let _ = crate::seat_next_send::read_limit(&cfg.data_dir);'
# NQ29 the default is a limit, not off
e3 crates/aibd/src/seat_next_send.rs \
   'pub const LIMIT_DEFAULT: u32 = 0;' \
   'pub const LIMIT_DEFAULT: u32 = 5;'
# NQ30 a number over the largest is taken (from the page; from the file)
e3 crates/aibd/src/seat_next_send.rs \
   '    (n <= LIMIT_MAX).then_some(n)' \
   '    (n <= LIMIT_MAX || true).then_some(n)'
un '        .filter(|n| *n <= LIMIT_MAX);' \
   '        .filter(|n| *n <= LIMIT_MAX || true);' \
   the_limit_file_reads_a_number_or_off
# NQ31 a pairing carried over an update moves the limit
cr crates/aibd/src/seat_next_send.rs \
   '    if crate::seat_input::held_as_user_page(&page).await || page.carried {' \
   '    if crate::seat_input::held_as_user_page(&page).await || (page.carried && false) {'
# NQ32–NQ33 (5b560 12-08): setting the limit starts every seat's count at 0 (counted from then)
# NQ32 the page's set does not restart the count (a seat past it is held at once)
e3 crates/aibd/src/seat_next_send.rs \
   '    auto().restart();' \
   '    let _ = auto().runs("");'
# NQ33 restart clears nothing
un '        self.0.clear();' \
   '        self.0.retain(|_, _| true);' \
   five_in_a_row_then_held_until_a_person_types
# NQ34 (afb95 REVIEW-pr947 L1) a user folder page moves / reads the limit
e3 crates/aibd/src/seat_next_send.rs \
   '    if crate::seat_input::held_as_user_page(&page).await || page.carried {' \
   '    if (false && crate::seat_input::held_as_user_page(&page).await) || page.carried {'
# NQ35–NQ37 (5b560 12-08 19:5x: seat_done on a next step was 404 thread_not_found): the seat reads and
# closes its own system thread; no other reader, no other name
e4() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_seat_closes_its_own_next_step_the_way_seat_done_does \
  -- cargo test -p aibd --locked --test seat_next_send a_seat_closes_its_own_next_step_the_way_seat_done_does; }
um() { python3 -I scripts/knife.py crates/aibd/src/messages.rs "$1" "$2" \
  --expect-fail "messages::tests::$3" \
  -- cargo test -p aibd --locked --lib "messages::tests::$3"; }
# NQ35 the system thread is not taken (the bug: seat_done 404)
e4 crates/aibd/src/messages.rs \
   '    let system = system_thread_of(thread_id, &me);' \
   '    let system = system_thread_of(thread_id, &me) && false;'
# NQ36 any reader's system thread is taken
um '            .any(|s| thread_id == thread_of(s, me))' \
   '            .any(|s| thread_id.ends_with(s) && !me.is_empty())' \
   a_system_thread_is_only_the_readers_own
# NQ37 a reader that is not a seat or a person key counts
um '    key_ok(me)' \
   '    (key_ok(me) || me.starts_with("system:"))' \
   a_system_thread_is_only_the_readers_own
# NQ38 (aeb5c REVIEW-pr962 N1) read_as takes any reader's system thread by its tail
e4 crates/aibd/src/messages.rs \
   '    let system = system_thread_of(thread_id, &me);' \
   '    let system = system_thread_of(thread_id, &me) || thread_id.ends_with("~system:next") || thread_id.ends_with("~system:drive");'
