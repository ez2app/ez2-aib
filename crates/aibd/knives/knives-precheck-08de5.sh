#!/usr/bin/env bash
# aib-knives: os=unix
# PC (08de5 12-03; 3e53b FINDING-ask-before-precheck-3e53b-1203, ebab8 18:22): what refuses a page act with no person
# needed is said before the owner's window. 重開 / 換模型 / 清對話 of a dgrs seat with the page's dgrs switch off, a 清對話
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
echo "KNIVES-OK precheck 4"
