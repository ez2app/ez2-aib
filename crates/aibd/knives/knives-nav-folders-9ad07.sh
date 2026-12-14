#!/usr/bin/env bash
# aib-knives: os=unix
# 分類夾 r2 knives NF2 NF6–NF9 NF11 NF13 NF16 NF16b NF17 NF17b (DESIGN-分類夾正式版-9ad07-1215 r2 §6, two reviews
# passed; 寫碼附記 2: NF8, NF16 and NF17 knife seat_input.rs, not nav_folders.rs): what aibd checks
# of a folder act, who may send one, its key and its event. Each, broken, turns its own test red.
# Run from the repo root. (the store's knives: crates/aib-store/knives/knives-nav-folders-store-9ad07.sh)
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
nu() { python3 -I scripts/knife.py crates/aibd/src/nav_folders.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "nav_folders::tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS nav_folders.rs: $3" >&2; }; }
ni() { python3 -I scripts/knife.py crates/aibd/src/nav_folders.rs "$1" "$2" \
        --expect-fail the_page_keeps_its_folders_in_aibd_and_only_the_built_in_page_may \
        -- cargo test -p aibd --locked --test nav_folders || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS nav_folders.rs (integration): $1" >&2; }; }
# NF16 and NF17 again against what the page gets back (afb95 code M: the 403 and its word, not only the source)
nsi() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
        --expect-fail the_page_keeps_its_folders_in_aibd_and_only_the_built_in_page_may \
        -- cargo test -p aibd --locked --test nav_folders || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS seat_input.rs (integration): $1" >&2; }; }
ns() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_input::tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS seat_input.rs: $3" >&2; }; }
# NF2 one press sent twice written twice: the replay arm falls through to a second write (reason: resend_wrote_again; 18992 code M1: no unreachable arm under -Dwarnings)
ni '                    return Ok(again);' '                    drop(again);'
# NF6 a key the act does not take (reason: unknown_key_taken)
nu '    if let Some(k) = o.keys().find(|k| !takes.contains(&k.as_str())) {' '    if let Some(k) = o.keys().find(|k| !takes.contains(&k.as_str()) && false) {' a_key_the_act_does_not_take_is_refused
# NF7 a done write journals nothing (reason: one_event_per_write)
ni '.is_some_and(|ev| st.store.append(vec![ev]).is_ok());' '.is_some_and(|ev| { drop(ev); true });'
# NF8 folder_put not listed for the page (reason: arm_not_in_page_acts)
ns $'    crate::nav_folders::PUT,\n    crate::assign::ADD,' '    crate::assign::ADD,' every_page_act_arm_is_listed
# NF9 a page that is neither proj nor ai (reason: folder_tab)
nu '        Some(t) if aib_store::nav_folders::TABS.contains(&t) => t.to_owned(),' '        Some(t) => t.to_owned(),' a_write_needs_its_rev_and_its_key
# NF11 a name of 41 taken (reason: long_name_taken)
nu '    if n == 0 || n > NAME_MAX || s.chars().any(|c| c.is_control() || is_hidden_char(c)) {' '    if n == 0 || n > NAME_MAX + 1 || s.chars().any(|c| c.is_control() || is_hidden_char(c)) {' a_name_of_forty_is_taken_and_forty_one_refused
# NF13 a zero-width or bidi character taken (reason: hidden_taken)
nu '    if n == 0 || n > NAME_MAX || s.chars().any(|c| c.is_control() || is_hidden_char(c)) {' '    if n == 0 || n > NAME_MAX || s.chars().any(|c| c.is_control()) {' a_name_with_a_hidden_character_is_refused
# NF16 a seat's token reaches the folders (reason: a_seat_token_reaches_the_folders)
ns $'            if crate::nav_folders::is_act(&body) {\n                return refuse(' $'            if crate::nav_folders::is_act(&body) && false {\n                return refuse(' the_folder_acts_answer_the_built_in_page_only
# NF17 a user folder page reaches the folders (reason: a_user_page_reaches_the_folders)
ns $'            if folders_from_user_page {\n' $'            if folders_from_user_page && false {\n' the_folder_acts_answer_the_built_in_page_only
# NF16b a seat's token reaches the folders: the page's call answers 200 (reason: seat_token_reaches)
nsi $'            if crate::nav_folders::is_act(&body) {\n                return refuse(' $'            if crate::nav_folders::is_act(&body) && false {\n                return refuse('
# NF17b a user folder page reaches the folders (reason: user_page_reaches)
nsi $'            if folders_from_user_page {\n' $'            if folders_from_user_page && false {\n'
# NF0b the control: a change to a comment only must leave every test these knives use green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name NF0b \
  --mark crates/aibd/src/nav_folders.rs '/// Every act of this module.' \
  --run 'test nav_folders::tests::=9' --tail nav_folders::tests:: \
  -- cargo test -p aibd --locked --lib nav_folders::tests:: \
  --then --run 'test the_page_keeps_its_folders_in_aibd_and_only_the_built_in_page_may=1' --tail the_page_keeps \
  -- cargo test -p aibd --locked --test nav_folders \
  --then --run 'test seat_input::tests::every_page_act_arm_is_listed=1' --tail every_page_act_arm_is_listed \
  -- cargo test -p aibd --locked --lib seat_input::tests::every_page_act_arm_is_listed \
  --then --run 'test seat_input::tests::the_folder_acts_answer_the_built_in_page_only=1' --tail the_folder_acts_answer \
  -- cargo test -p aibd --locked --lib seat_input::tests::the_folder_acts_answer_the_built_in_page_only || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS NF0b control" >&2; }
if [ -n "$KNIFE_MISS" ]; then echo "knives-nav-folders: ${#KNIFE_MISS} 把沒咬" >&2; exit 1; fi
echo "knives-nav-folders: 全咬"
