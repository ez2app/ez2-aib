#!/usr/bin/env bash
# aib-knives: os=unix
# aib-support knives: each rule that keeps something private out of a report, or keeps the user
# in charge of the file, is taken away once and must turn its own test red. From the repo root.
set -eo pipefail
set -eu
sup_shape() { python3 -I scripts/knife.py crates/aib-support/src/shape.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-support --locked --lib "shape::tests::$3"; }
sup_lib() { python3 -I scripts/knife.py crates/aib-support/src/lib.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-support --locked --lib "tests::$3"; }
sup_gather() { python3 -I scripts/knife.py crates/aib-support/src/gather.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-support --locked --lib "gather::tests::$3"; }
sup_save() { python3 -I scripts/knife.py crates/aib-support/src/save.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-support --locked --lib "save::tests::$3"; }
sup_main() { python3 -I scripts/knife.py crates/aib-support/src/cli.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-support --locked --test run "$3"; }
sup_words() { python3 -I scripts/knife.py crates/aib-support/src/words.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-support --locked --lib "tests::$3"; }
sup_run() { python3 -I scripts/knife.py crates/aib-support/src/gather.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-support --locked --test run "$3"; }
# SUP1 a long run of letters and digits (a key, a digest) has a shape
sup_shape '        .any(|run| run.len() > RUN_MAX)' '        .any(|run| run.len() > RUN_MAX && run.is_empty())' \
   a_path_an_address_a_sentence_or_a_key_has_no_shape
# SUP2 a code may hold a path
sup_shape "matches!(b, b'_' | b':' | b'-')" "matches!(b, b'_' | b':' | b'-' | b'/' | b'U')" \
   a_path_an_address_a_sentence_or_a_key_has_no_shape
# SUP3 any word may follow a version
sup_shape '["alpha", "beta", "preview", "pre", "rc"].contains(&word) &&' '["alpha", "beta", "preview", "pre", "rc"].contains(&word) | (word.len() > 3) &&' \
   a_path_an_address_a_sentence_or_a_key_has_no_shape
# SUP4 only this account's whole name is looked for
sup_shape '            .any(|part| part.chars().count() >= 3 && name.contains(&part) || part == name)' \
   '            .any(|part| part.chars().count() >= 3 && name.is_empty() || part == name)' \
   a_name_that_holds_this_accounts_name_is_not_shown
# SUP5 any text is a build's label
sup_shape '    (number(a) && number(b)).then(|| s.to_owned())' '    (number(a) || number(b)).then(|| s.to_owned())' \
   the_programs_own_values_keep_theirs
# SUP6 a plugin AIB does not know is named without being asked
sup_lib '    if !choice.names {' '    if !choice.names && p.known {' \
   a_plugin_aib_does_not_know_is_named_only_when_asked
# SUP7 a version may have as many parts as an address
sup_shape '    (few && parts.len() <= 3 &&' '    (few && parts.len() <= 4 &&' \
   a_path_an_address_a_sentence_or_a_key_has_no_shape
# SUP8 a part the user left out is still there
sup_lib '        if choice.leave_out.contains(&part) {' '        if choice.leave_out.contains(&part) && part != Part::Plugins {' \
   a_part_left_out_shows_none_of_its_lines_and_says_so
# SUP9 a row nobody decided on is dropped without a word
sup_lib '    if unnamed > 0 {' '    if unnamed > 0 && out.is_empty() && failed == 0 {' \
   a_row_not_known_here_is_said_and_a_failed_one_does_not_look_like_none
# SUP10 what was left out for its shape is not counted
sup_lib '    value.unwrap_or_else(|| {' '    value.or(Some("?".to_owned())).unwrap_or_else(|| {' \
   every_value_left_out_is_counted_once
# SUP11 a part that could not be read is shown as empty
sup_lib '            None => line(w.unread),' '            None => line(w.none),' \
   a_part_that_could_not_be_read_is_not_shown_as_empty
# SUP12 a new self-check row needs no decision
sup_lib '    "windows_job",' '    "windows_jobs",' \
   every_row_of_the_self_check_has_been_decided_on
# SUP13 the list denies the names although they are in
sup_lib '        let names_in = i == words::NEVER_NAMES && tally.named > 0;' '        let names_in = i == words::NEVER_NAMES && tally.named > 99;' \
   a_plugin_aib_does_not_know_is_named_only_when_asked
# SUP14 a file that is no list of rows is an empty one
sup_gather '    rows.as_array()?.iter().map(check_of).collect()' \
   '    Some(rows.as_array()?.iter().filter_map(check_of).collect())' \
   what_is_no_list_of_rows_is_not_read_as_an_empty_one
# SUP15 a report writes over one that is there
sup_save '        how.write(true).create_new(true);' '        how.write(true).create(true).truncate(true);' \
   a_second_report_never_writes_over_the_first
# SUP16 the file does not get its own rights (0400, so that no umask hides the change)
sup_save '            how.mode(0o600);' '            how.mode(0o400);' \
   only_the_owner_reads_it_and_a_link_is_not_followed
# SUP17 it saves without being told to
sup_lib '        (false, false) => Next::Stop,' '        (false, false) => Next::Save,' \
   it_is_saved_only_when_told_to_or_after_a_yes
# SUP18 what is saved is not what was shown
sup_main '        Some(folder) => save::save(&folder, now, report.text()),' \
   '        Some(folder) => save::save(&folder, now, report.text().trim_end()),' \
   what_is_saved_is_what_was_shown_byte_for_byte
# SUP19 an argument it does not know is passed over
sup_main '            _ => return None,' '            _ => {}' \
   an_unknown_word_does_nothing
# SUP20 the report is lost when a self-check row failed
sup_run '    out.status.code()?;' '    out.status.code().filter(|c| *c == 0)?;' \
   an_aibd_that_says_too_much_is_not_repeated
# SUP21 without aibd the built-in plugins look as if there were none
sup_lib '    if !facts.builtins_read {' '    if !facts.builtins_read && facts.at > 0 {' \
   a_part_that_could_not_be_read_is_not_shown_as_empty
# SUP22 an empty answer is a yes
sup_lib '    matches!(said.trim().to_lowercase().as_str(), "y" | "yes")' '    matches!(said.trim().to_lowercase().as_str(), "y" | "yes" | "")' \
   it_is_saved_only_when_told_to_or_after_a_yes
# SUP23 a person at the terminal is not asked
sup_lib '        (false, true) => Next::Ask,' '        (false, true) => Next::Save,' \
   it_is_saved_only_when_told_to_or_after_a_yes
# SUP24 what this account is called is not passed on
sup_main '    let report = make(&facts, &a.choice, lang, &gather::account_names());' '    let report = make(&facts, &a.choice, lang, &gather::account_names()[..0]);' \
   plugins_are_read_from_their_folder_and_named_only_when_asked
# SUP25 a plugin whose program cannot run looks fine
sup_run '            Some(no) => no.word(),' '            Some(_) => "ok",' \
   plugins_are_read_from_their_folder_and_named_only_when_asked
# SUP26 a link in the way is followed
sup_save '        how.write(true).create_new(true);' '        how.write(true).create(true);' \
   only_the_owner_reads_it_and_a_link_is_not_followed
# SUP27 switches that could not be read look like on
sup_lib '            None => "switch_unread",' '            None => "on",' \
   switches_that_could_not_be_read_are_not_shown_as_on
# SUP28 the names are said to be in when none is
sup_lib '        let names_in = i == words::NEVER_NAMES && tally.named > 0;' '        let names_in = i == words::NEVER_NAMES && choice.names;' \
   names_are_said_to_be_in_only_when_they_are
# SUP29 a name held back for the account's sake is called a wrong shape
sup_lib '        None => tally.held += 1,' '        None => tally.hidden += 1,' \
   a_name_that_may_be_the_accounts_is_held_back_and_that_is_said
# SUP30 a folder of a built-in plugin's name looks like one that runs
sup_gather '            _ if taken => "name_of_builtin",' '            _ if taken && m.commands.is_empty() => "name_of_builtin",' \
   a_folder_of_a_builtins_name_is_not_that_plugin
# SUP31 a plugin folder that could not be read looks like none
sup_lib '    if !facts.folders_read {' '    if !facts.folders_read && facts.at > 0 {' \
   a_part_that_could_not_be_read_is_not_shown_as_empty
# SUP32 the self-check runs although the user left it out
sup_run '        .filter(|_| !choice.leave_out.contains(&Part::Checks))' '        .filter(|_| !choice.leave_out.contains(&Part::Checks) || at > 0)' \
   a_self_check_left_out_is_not_run
# SUP33 a version may be as long as a phone number
sup_shape '    let few = s.bytes().filter(u8::is_ascii_digit).count() <= 7;' '    let few = s.bytes().filter(u8::is_ascii_digit).count() <= 9;' \
   each_shape_ends_where_it_says
# SUP34 a word of the report is explained in three languages only
sup_words 'paid_not_checked = 付費外掛' '付費外掛' \
   every_word_is_explained_in_every_language
# SUP35 half of what a killed aibd said is read
sup_run '    out.status.code()?;' '    let _ = out.status.code();' \
   an_aibd_that_was_killed_is_not_read
# SUP36 one of the places the account's name is in is not looked at
sup_run '    ["USER", "LOGNAME", "USERNAME"]' '    ["USER", "USERNAME", "USERNAME"]' \
   the_accounts_name_is_taken_from_every_place_that_has_it
# SUP37 a plugin area that cannot be read is taken as read
sup_gather '        folders_read: found.is_ok(),' '        folders_read: found.is_ok() || builtin.is_empty(),' \
   switches_or_a_plugin_area_that_cannot_be_read_are_not_guessed
# SUP38 another program's version is taken for aibd's
sup_lib '            let named = words.next() == Some("aibd");' '            let named = words.next().is_some();' \
   a_version_line_is_taken_only_from_an_aibd_and_a_free_label_never
# SUP39 a code may hold a website
sup_shape "matches!(b, b'_' | b':' | b'-')" "matches!(b, b'_' | b':' | b'-' | b'.')" \
   each_shape_ends_where_it_says
# SUP40 only a plugin's first command is looked at
sup_gather '        let no = m.commands.iter().find_map(|c| {' '        let no = m.commands.iter().take(1).find_map(|c| {' \
   every_command_has_to_run_and_every_strange_folder_counts
# SUP41 without a home the built-in plugins' switches are taken as read
sup_gather '    let builtins_read = home.is_some() && from.builtin.is_some();' '    let builtins_read = from.builtin.is_some();' \
   with_nothing_to_ask_every_part_is_unread
