#!/usr/bin/env bash
# aib-knives: os=unix
# QT (08de5 12-03 無終端機第 2 段; 3e53b M1 and 16:10): with no console window the page's 「結束 AIB」 ends aibd. Only the
# confirmed built-in page's aib_quit act does it (everyone else is refused and aibd keeps running), and it stops aibd the
# way a signal does. Every mutant keeps its names in use (-D warnings).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
qu() { python3 -I scripts/knife.py crates/aibd/src/quit.rs "$1" "$2" --expect-fail "quit::tests::$3" -- cargo test -p aibd --locked --lib "quit::tests::$3"; }
qa() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aibd --locked --test quit_api "$4"; }
# QT1 a user folder page may end AIB
qu '    if user_page {' '    if false && user_page { // knife' a_user_folder_page_may_not_end_aib
# QT2 the act answers but never wakes the server
qa crates/aibd/src/quit.rs '    ask();' '    let _ = ask; // knife' only_the_confirmed_page_ends_aib_and_every_other_ask_leaves_it_running
# QT3 the server does not listen for the page's ask
qa crates/aibd/src/server.rs '            () = crate::quit::asked() => tracing::info!("aibd stopping: the page asked"),' '            () = std::future::pending::<()>() => tracing::info!("aibd stopping: the page asked"), // knife' only_the_confirmed_page_ends_aib_and_every_other_ask_leaves_it_running
# QT4 (f163c seg2a M1) the act is never told the page is a user folder page
qa crates/aibd/src/seat_input.rs '            return crate::quit::act(&page, held_as_user_page(&page).await);' '            return crate::quit::act(&page, false && held_as_user_page(&page).await); // knife' only_the_confirmed_page_ends_aib_and_every_other_ask_leaves_it_running
# QT5 (3e53b seg2a N1, ebab8 16:23) a seat token reaches aib_quit: the seat path grows an aib_quit branch
qa crates/aibd/src/seat_input.rs '            if crate::threads::is_thread_act(&body) {' '            if body.get("type").and_then(Value::as_str) == Some(crate::quit::KIND) { crate::quit::ask(); return refuse(StatusCode::FORBIDDEN, "knife", "knife"); } if crate::threads::is_thread_act(&body) { // knife' only_the_confirmed_page_ends_aib_and_every_other_ask_leaves_it_running
echo "KNIVES-OK quit 5"
