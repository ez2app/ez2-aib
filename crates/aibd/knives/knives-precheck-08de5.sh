#!/usr/bin/env bash
# aib-knives: os=unix
# PC (08de5 12-03; 3e53b FINDING-ask-before-precheck-3e53b-1203, ebab8 18:22): what refuses a page act with no person
# needed is said before the owner's window (PC5–PC7: a repo copy's base and room; PC8–PC9: a ctl-opened dgrs seat is said as such, 12-05). 重開 / 換模型 / 清對話 of a dgrs seat with the page's dgrs switch off, a 清對話
# with no handoff, and a repo given to a seat that cannot take it are refused with no window. Mutants keep names in use.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# PC1 the restart gate asks the fingerprint with the page's dgrs switch off (restart / model / clear refuse after it)
python3 -I scripts/knife.py crates/aibd/src/repos.rs '    if dgrs_off_here(meta.mode.as_deref(), crate::seat_input::dgrs_input_on()) {' '    if false && dgrs_off_here(meta.mode.as_deref(), crate::seat_input::dgrs_input_on()) { // knife' --expect-fail a_page_act_that_cannot_happen_asks_no_fingerprint -- cargo test -p aibd --locked --test seats_precheck_no_window a_page_act_that_cannot_happen_asks_no_fingerprint
# PC2 a clear with no handoff asks the fingerprint before it is refused
python3 -I scripts/knife.py crates/aibd/src/seat_clear.rs '    if let Err((s, c, m)) = preflight(&st, seat_id, asked_at).await {' '    if let Err((s, c, m)) = preflight(&st, seat_id, asked_at).await.map(|_| ()).or(Ok::<(), Why>(())) { // knife' --expect-fail a_dgrs_seat_starts_from_the_page_only_through_the_owner -- cargo test -p aibd --locked --test seats_page_dgrs_asks a_dgrs_seat_starts_from_the_page_only_through_the_owner
# PC3 a repo the open cannot take is checked only at the repo's own step, after the host seat's window
python3 -I scripts/knife.py crates/aibd/src/seats.rs '        if let Err(r) = repo_ready(&st, &req, name).await {' '        if let Err(r) = repo_ready(&st, &req, name).await.map(|_| ()).or(Ok::<(), Box<Response>>(())) { // knife' --expect-fail a_page_act_that_cannot_happen_asks_no_fingerprint -- cargo test -p aibd --locked --test seats_precheck_no_window a_page_act_that_cannot_happen_asks_no_fingerprint
# PC4 a used clear key is checked again before it is answered (a replay of a done clear, its handoff used up, is refused)
python3 -I scripts/knife.py crates/aibd/src/seat_clear.rs '            return used_key_answer(request == idem.request, status, response)' '            let _ = used_key_answer(request == idem.request, status, response); // knife' --expect-fail the_page_clears_a_seat_onto_a_new_conversation_that_reads_its_handoff -- cargo test -p aibd --locked --test seat_clear the_page_clears_a_seat_onto_a_new_conversation_that_reads_its_handoff
# PC5 a base the copy cannot start on (or no room for a copy) is said only after the repo open's fingerprint (ebab8 12-05 00:18)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '        crate::repos::copy_possible(&pre, &work, &hooks, base.as_deref())' '        { let _ = (&pre, &work, &hooks, &base); Ok::<(), &str>(()) } // knife' --expect-fail a_repo_reaches_a_seat_only_through_the_owners_fingerprint -- cargo test -p aibd --locked --test seats_page_open_repo a_repo_reaches_a_seat_only_through_the_owners_fingerprint
# PC6 before the fingerprint, a commit the registered repo has but no branch reaches passes (the copy, branches only, has it not)
python3 -I scripts/knife.py crates/aibd/src/repos.rs '        Ok(r) if !r.trim().is_empty() => Ok(()),' '        Ok(_) => Ok(()), // knife' --expect-fail a_tree_opens_only_while_the_settings_are_what_was_registered -- cargo test -p aibd --locked --lib repos::tests::a_tree_opens_only_while_the_settings_are_what_was_registered
# PC7 before the fingerprint, nine copies in use pass
python3 -I scripts/knife.py crates/aibd/src/repos.rs '    let copies = repo_copies(seat_work);' '    let copies = repo_copies(seat_work).min(0); // knife' --expect-fail a_tree_opens_only_while_the_settings_are_what_was_registered -- cargo test -p aibd --locked --lib repos::tests::a_tree_opens_only_while_the_settings_are_what_was_registered
# PC8 a seat the start token (ctl) opened is written as one the page opened (3e53b FINDING-ctl-open-dgrs-no-owner, ebab8 12-05 00:30 B)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    payload["opened_via"] = serde_json::json!(if opened_by.is_some() { "page" } else { "ctl" });' '    payload["opened_via"] = serde_json::json!("page"); // knife' --expect-fail a_seat_opens_by_persona_and_shows_persona_provider_and_mode -- cargo test -p aibd --locked --test seats_open a_seat_opens_by_persona_and_shows_persona_provider_and_mode
# PC9 the page does not mark a ctl-opened dgrs seat on its card
python3 -I scripts/knife.py apps/web/dist/ws.js "        for (const e of ev) if (e.type === 'seat.opened' && e.payload && e.payload.seat_id && e.payload.opened_via === 'ctl' && e.payload.mode === 'dgrs') S.seatCtl[e.payload.seat_id] = true;" "        for (const e of ev) if (e.type === 'seat.opened' && e.payload && e.payload.seat_id && e.payload.opened_via === 'ctl-knife' && e.payload.mode === 'dgrs') S.seatCtl[e.payload.seat_id] = true;" --expect-fail the_page_is_checked_without_a_browser -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
echo "KNIVES-OK precheck 9"
