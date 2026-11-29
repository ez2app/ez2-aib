#!/usr/bin/env bash
# aib-knives: os=unix   # the link, replaced-entry and older-version tests are cfg(unix)
# DC1–DC20, DA1–DA2 (6770f IFACE-disk-clean-6770f-1127 r1; 3e53b PRE-READ-plugins-perf-clean r1 C1–C3 / A1–A2):
# the built-in plugin disk-clean lists only what its fixed table names, keeps the current / pinned / newer /
# running ones, never a link, takes ids and never paths, moves only the very entry it scanned, keeps the trash
# seven days and empties only what the window named; a plugin file's text cannot draw itself as something else and built-in is never its developer word.
# Each, broken, turns its own test red.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
dc() { python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs "$1" "$2" --expect-fail "disk_clean::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean::tests::$3"; }
# DC1 (C1, M1) clean_apply takes a path, or any key beside ids
dc '        .any(|k| !matches!(k.as_str(), "type" | "ids" | "ticket"))' '        .any(|k| !matches!(k.as_str(), "type" | "ids" | "ticket") && false) // knife' clean_apply_takes_ids_only
# DC2 (C2) an entry that is a link is listed
dc '            if m.file_type().is_symlink() {' '            if m.file_type().is_symlink() && false { // knife' a_link_is_never_listed_and_a_linked_folder_lists_nothing
# DC3 (C3) the table reaches a login file
dc '        &[".npm", "_cacache"],' '        &[".npm", "auth.json"], // knife' every_rule_stays_away_from_logins_and_settings
# DC4 an entry swapped after the scan is planned as a move (the plan's own look; the look right before the move is DC4b:
#     apply as a whole cannot tell the two apart, each alone answers "changed", so each has its own test)
dc '            Ok(_) if ident(&row.path) == Some(row.ident) => {}' '            Ok(m) if ident(&row.path) == Some(row.ident) || !m.file_type().is_symlink() => {} // knife' the_plan_does_not_take_an_entry_replaced_after_the_scan
# DC4b an entry swapped after the plan is moved
dc '        if at_move.is_err() || ident(&row.path) != Some(row.ident) {' '        if at_move.is_err() { // knife' an_entry_replaced_after_the_plan_is_not_moved
# DC5 the trash is emptied before seven days
dc 'pub const PURGE_SECS: u64 = 7 * 86_400;' 'pub const PURGE_SECS: u64 = 0; // knife' the_trash_keeps_an_item_seven_days_and_empties_on_ask
# DC6 the current version is listed
dc '        let reason = if current.as_deref() == Some(name.as_str()) {' '        let reason = if current.as_deref() == Some(name.as_str()) && false { // knife' only_versions_older_than_the_current_one_are_listed
# DC7 what a running process uses is listed
dc '        let reason = reason.or_else(|| in_use(procs, &p).then_some("in_use"));' '        let reason = reason.or_else(|| (in_use(procs, &p) && false).then_some("in_use")); // knife' what_a_running_program_uses_is_left_alone
# DC8 AIB's pinned copilot version is listed
dc '        } else if rule.keep == Keep::Newest && name == aib_seatopen::COPILOT_PINNED {' '        } else if rule.keep == Keep::Newest && name == aib_seatopen::COPILOT_PINNED && false { // knife' copilot_keeps_the_newest_and_the_pinned_version
# DC9 processes that cannot be read are taken as none running
dc '    let Some(procs) = procs else {' '    let Some(procs) = procs.or(Some(&[][..])) else { // knife' what_a_running_program_uses_is_left_alone
# DC10 an app's cache is listed while the app runs
dc '    if app_running(procs, rule.busy) {' '    if app_running(procs, rule.busy) && false { // knife' what_a_running_program_uses_is_left_alone
# DC12 (3e53b / f163c REVIEW-diskclean-337d57e9 N1) emptying deletes an item moved in after the window
dc '        if only.is_some_and(|o| !o.contains(&name)) {' '        if only.is_some_and(|o| !o.contains(&name)) && false { // knife' emptying_deletes_only_the_items_the_window_named
# DC13 (N1) the owner's yes for emptying binds no item list
dc '        params: serde_json::to_vec(&json!({"empty": true, "items": items})).unwrap_or_default(),' '        params: serde_json::to_vec(&json!({"empty": true, "items": &items[..0]})).unwrap_or_default(), // knife' emptying_deletes_only_the_items_the_window_named
# DC14 (N3) the trash is made and written through a link above it
dc '            .is_ok_and(|m| m.file_type().is_symlink())' '            .is_ok_and(|m| m.file_type().is_symlink() && false) // knife' a_trash_reached_through_a_link_is_never_written
# DC15 (f163c REVIEW-diskclean2-4b0b8a87 N2) a yes for another list is taken as no yes at all, never asked again
dc '    if approved_some() {' '    if approved_some() && false { // knife' a_yes_for_another_list_asks_again
# DC16 (N1) the trash count takes a file that is no item
dc '    let items = trash_items(trash);' '    let items: Vec<String> = std::fs::read_dir(trash).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default(); // knife' a_yes_for_another_list_asks_again
# DC17 (ebab8 11-28) an empty trash still shows the card and asks the fingerprint
dc '    if listed.is_empty() {' '    if listed.is_empty() && false { // knife' an_empty_trash_is_refused_before_the_card_and_the_fingerprint
# DC18 an empty trash is answered, but with another reason than trash_empty
dc '        return Some("trash_empty");' '        return Some("trash_changed"); // knife' an_empty_trash_is_refused_before_the_card_and_the_fingerprint
# DC19 (f163c AUDIT-empty-finger #7; ebab8 #8) ids naming no row of the scan count as rows
dc '        .filter(|i| scan.rows.iter().any(|(r, _)| r == *i))' '        .filter(|_| scan.at < u64::MAX) // knife' ids_naming_no_row_of_the_scan_ask_nothing
# DC20 (#7) clean_apply naming no row still shows the card and asks the fingerprint
dc '    if known_ids(&scan, &ids) == 0 {' '    if known_ids(&scan, &ids) == 0 && false { // knife' ids_naming_no_row_of_the_scan_ask_nothing
# DC11 (共通) a user folder page or a carried pairing moves or empties
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            let cleans_not_from_this_page = held_as_user_page(&page).await || page.carried;' \
  '            let cleans_not_from_this_page = held_as_user_page(&page).await || page.carried && false; // knife' \
  --expect-fail seat_input::tests::disk_clean_moves_from_the_built_in_page_in_this_pairing_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::disk_clean_moves_from_the_built_in_page_in_this_pairing_only
# DA1 (A1) a direction control in a plugin's shown text is taken
python3 -I scripts/knife.py crates/aib-plugin/src/info.rs \
  '        && !s.chars().any(is_direction_control)' \
  '        && !s.chars().any(|c| is_direction_control(c) && false) // knife' \
  --expect-fail info::tests::text_that_would_draw_itself_as_something_else_is_refused \
  -- cargo test -p aib-plugin --locked --lib info::tests::text_that_would_draw_itself_as_something_else_is_refused
# DA2 (A2) built-in is read from the developer word
python3 -I scripts/knife.py crates/aibd/src/plugins_page.rs \
  '                with_info(row, m, false)' \
  '                with_info(row, m, m.info.developer.as_deref() == Some("Ez2")) // knife' \
  --expect-fail plugins_page::tests::a_third_party_that_writes_ez2_is_not_builtin_and_says_what_it_says \
  -- cargo test -p aibd --locked --lib plugins_page::tests::a_third_party_that_writes_ez2_is_not_builtin_and_says_what_it_says
# N8 (f163c REVIEW-chain 1b78) a path in another letter case is taken as another folder
dc '        .all(|b| a.next().is_some_and(|x| fold(x) == fold(b)))' '        .all(|b| a.next().is_some_and(|x| fold(x) == fold(b) && x == b)) // knife' a_path_is_in_a_folder_whatever_its_letter_case
echo "disk-clean knives: 23/23 bite"
