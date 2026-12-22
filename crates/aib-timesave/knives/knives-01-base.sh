#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knives: timeout=60m
# The base of the time-saving plugins (DESIGN-four-plugins-delta-1222-r3): every guard that keeps an opinion from making
# something run less, or something that did not run from looking well. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# FILE is written out in each function (not a variable): aib-xtask knife-anchors reads it
ro() { python3 -I scripts/knife.py crates/aib-timesave/src/round.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-plugins --locked --test together "$3"; }
ru() { python3 -I scripts/knife.py crates/aib-timesave/src/round.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
as() { python3 -I scripts/knife.py crates/aib-timesave/src/ask.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
at() { python3 -I scripts/knife.py crates/aib-timesave/src/ask.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-plugins --locked --test together "$3"; }
en() { python3 -I scripts/knife.py crates/aib-timesave/src/engines.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-plugins --locked --test together "$3"; }
le() { python3 -I scripts/knife.py crates/aib-timesave/src/ledger.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
tr_() { python3 -I scripts/knife.py crates/aib-timesave/src/tree.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
de() { python3 -I scripts/knife.py crates/aib-timesave/src/detect.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
cl() { python3 -I scripts/knife.py crates/aib-timesave/src/bin/aib-timesave.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --test cli "$3"; }
sa() { python3 -I scripts/knife.py crates/aib-timesave/src/said.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
wr() { python3 -I scripts/knife.py crates/aib-timesave/src/wrong.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
lt() { python3 -I scripts/knife.py crates/aib-timesave/src/ledger.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-plugins --locked --test together "$3"; }
dd() { python3 -I scripts/knife.py crates/aib-timesave/src/decide.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
sl() { python3 -I scripts/knife.py crates/aib-timesave/src/shell.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
ss() { python3 -I scripts/knife.py crates/aib-timesave/src/shell.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --test samples "$3"; }
sm() { python3 -I scripts/knife.py crates/aib-timesave/src/detect.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --test samples "$3"; }
rc() { python3 -I scripts/knife.py crates/aib-timesave/src/round.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --test cli "$3"; }
sv() { python3 -I scripts/knife.py crates/aib-timesave/src/saved.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --lib "$3"; }
# TB1 what ② would hold back is not run
ro '        .filter(|n| state(*n) == State::Wait)' \
   '        .filter(|n| state(*n) == State::Wait && !said.cannot.contains_key(items[*n].id())) // knife' \
   every_combination_runs_every_item_and_ends_as_without_plugins
# TB2 what ③ would not run again is not run
ro '        .filter(|n| state(*n) == State::Wait)' \
   '        .filter(|n| state(*n) == State::Wait && !said.same.contains_key(items[*n].id())) // knife' \
   every_combination_runs_every_item_and_ends_as_without_plugins
# TB3 a rank takes a test ahead of its build
ru '    by_stage.sort_by_key(|n| items[*n].ask.stage);' '    by_stage.sort_by_key(|n| o.rank.get(items[*n].id()).copied()); // knife' \
   a_rank_never_takes_a_test_ahead_of_its_build_and_one_without_stays
# TB4 something did not run, and the round is all well
ro '        } else if self.failed.is_none()' '        } else if self.complete || self.failed.is_none()' \
   something_that_did_not_run_is_never_all_well
# TB5 a round is gone on with after the project changed
ro '    if marks.iter().any(|m| m.source != now.source) {' '    if marks.is_empty() { // knife' \
   a_round_that_broke_off_goes_on_only_with_nothing_changed
# TB6 the round does not stop at a red one
ro '        if failed.is_some() || stop || red {' '        if failed.is_some() || stop { // knife' \
   what_failed_runs_first_and_the_round_stops_there_until_it_is_right
# TB7 an item that is not on the list is taken
as '            if !self.items.contains_key(o.id()) {' '            if !self.items.contains_key(o.id()) && false { // knife' \
   an_id_that_is_not_ours_or_comes_twice_drops_the_answer
# TB8 an item twice is taken
as '            if !seen.insert(o.id()) {' '            if !seen.insert(o.id()) && false { // knife' \
   an_id_that_is_not_ours_or_comes_twice_drops_the_answer
# TB9 not known then and not known now is "the same"
as '    a.is_some() && a == b' '    a == b // knife' \
   same_is_judged_again_and_a_row_that_is_not_its_last_drops_the_answer
# TB10 one that failed the last time counts as the same again
as '            if l.state == "bit"' '            if !l.state.is_empty() // knife' \
   same_is_judged_again_and_a_row_that_is_not_its_last_drops_the_answer
# TB11 ② is believed without looking
as '            if missing(Path::new(&self.ask.root), need) == Some(true) {' '            if !self.ask.root.is_empty() || missing(Path::new(""), need).is_some() { // knife' \
   a_need_is_looked_at_again
# TB12 a plugin that ended badly is believed
at '            Ended::Exit(Some(0)) => {}' '            Ended::Exit(Some(_)) => {} // knife' \
   an_answer_that_lies_is_dropped_and_not_one_item_is_lost
# TB13 the time of the four is not added up
at '        self.left = self.left.saturating_sub(r.took);' '        // knife' \
   stuck_plugins_cost_the_budget_once_and_no_more
# TB14 ③ is asked before a release
at $'            SHADOW,\n            if release {' $'            SHADOW,\n            if release && false { // knife' \
   before_a_release_what_could_hold_back_is_not_even_asked
# TB15 an answer in another form is read
at '        if a.v != api::V {' '        if a.v != api::V && false { // knife' \
   an_answer_that_lies_is_dropped_and_not_one_item_is_lost
# TB16 no test ran, and it passed
dd '        Some(Ran::None) => return (State::NoRun, Some("nothing-ran")),' '        Some(Ran::None) => return (State::Bit, None), // knife' \
   it_passed_only_when_everything_a_pass_stands_on_is_there
# TB17 a row cut short takes the next one with it
le '            f.write_all(b"\n").map_err(e)?;' '            // knife' \
   a_round_broken_off_says_which_item_it_was_at_and_the_others_stand
# TB18 a row from the future is used
le '                .filter(|t| *t <= now + AHEAD_MS)' '                .filter(|t| *t <= now + AHEAD_MS || *t > 0) // knife' \
   a_row_from_the_future_or_that_does_not_read_is_counted_not_used
# TB19 two rounds of one project at once
le $'    aib_ledger::take_lock(&dir.join("round.lock"), Duration::from_millis(200))\n' $'    std::fs::File::create(dir.join("round.lock"))\n' \
   two_rounds_of_one_project_do_not_run_at_once_and_the_newest_counts
# TB20 a link that leads out of the project counts as known
tr_ '                whole &= inside || to.is_ok_and(|t| place == In::Packages && t.is_file());' \
   '                whole &= inside || to.is_ok(); // knife' a_link_that_leads_out_makes_it_not_known
# TB21 a setting's value does not count
tr_ '        parts.push(v.into_encoded_bytes());' '        parts.push(v.into_encoded_bytes()[..0].to_vec()); // knife' \
   a_setting_counts_and_the_shells_own_do_not
# TB22 the line npm writes where there is no test counts as a test
de '    commands(line).all(|w| matches!(w[0], "echo" | "exit" | "true" | ":"))' '    commands(line).all(|w| matches!(w[0], "exit" | "true" | ":")) // knife' \
   what_is_missing_is_said_and_nothing_is_made_up
# TB23 a file the commands load changed, and they are not shown again
de '    LOADED.contains(&name) || LOADED_AS' '    LOADED_AS' \
   the_sum_changes_with_a_command_a_line_behind_it_or_a_file_it_loads
# TB24 the project's own commands run before anyone saw them
cl '    } else if !known {' '    } else if !known && false { // knife' \
   a_projects_own_commands_run_only_after_a_person_saw_them_and_again_when_changed
# TB25 any sum is a yes
cl '    let yes = |c: &str| c.len() >= 12 && now.starts_with(c);' '    let yes = |c: &str| c.len() >= 12; // knife' \
   a_projects_own_commands_run_only_after_a_person_saw_them_and_again_when_changed
# TB26 a pass is kept though what was built is not what it was right after it
ro '            let same = |p: &&Past| here.of_commit || p.built.as_ref() == now.map(|m| &m.built);' '            let same = |_: &&Past| true; // knife' \
   a_round_that_broke_off_goes_on_only_with_nothing_changed
# TB27 a round is gone on with for other checks
ro '        return Err("other-checks");' '        // knife' a_round_that_broke_off_goes_on_only_with_nothing_changed
# TB28 the engine broke after every one had passed: closed as if it were whole
ro '    if complete && failed.is_none() && !aib_sys::stop::asked() {' '    if complete && !aib_sys::stop::asked() { // knife' \
   an_engine_that_broke_is_never_all_well_whatever_the_items_say
# TB29 the ones that were not started are said not to have run, instead of waiting
ro '            if state(*n) == State::Wait && failed.is_none() && (red || stop) {' '            if state(*n) == State::Wait && failed.is_none() && stop { // knife' \
   knives_stop_at_the_first_red_one_and_go_on_from_there
# TB30 files changed while it ran, and nobody is told
ro '                (Some(a), Some(b)) => moved.extend(b.moved_since(a)),' '                (Some(_), Some(_)) => {} // knife' \
   files_that_change_while_it_runs_are_said_and_the_results_stand_for_nothing_later
# TB31 the same, and its results are kept as those of the first files
lt '            past.tree = None;' '            // knife' \
   files_that_change_while_it_runs_are_said_and_the_results_stand_for_nothing_later
# TB32 a round broken off by hand is closed
rc '    if complete && failed.is_none() && !aib_sys::stop::asked() {' '    if complete && failed.is_none() { // knife' \
   a_round_stopped_by_hand_goes_on_where_it_was
# TB33 what was red the last time is not one batch
ru '        out[at..].sort_by_key(|n| !items[*n].red_before());' '        let _ = at; // knife' \
   what_was_red_is_one_batch_at_the_front_of_its_stage
# TB34 a test that may watch for ever is not told that nobody looks
en '            env.push(("CI".into(), "true".into()));' '            // knife' something_that_did_not_run_is_never_all_well
# TB35 node's lines for a group whose tests were left out count as passed
sa '        (false, false) if s.by_node => s.names.push(name),' '        (false, false) if s.by_node => s.passed = true,' \
   a_green_end_with_no_test_passed_is_not_a_pass
# TB36 go: every test left out, and the package counts
sa '        s.none = s.go_skip;' '        s.passed = s.go_skip; // knife' a_green_end_with_no_test_passed_is_not_a_pass
# TB37 a tool that does not say is taken to have run a test
sa $'        Ran::Unknown\n    }' $'        Ran::Some\n    }' a_green_end_with_no_test_passed_is_not_a_pass
# TB38 a test that failed is hidden behind "no tests found"
sa '    s.ends_for_none && !s.passed && !s.failed' '    s.ends_for_none && !s.passed // knife' \
   a_bad_end_for_no_test_is_told_from_a_test_that_failed
# TB39 a file of somebody else's among the rounds is read, and deleted with the old ones
le ' && ms.len() == 15 && digits(pid))' ' && digits(pid))' a_long_list_is_kept_whole_and_a_strange_file_is_no_round
# TB40 installed packages do not count
tr_ '            if out.len() > FILES_MAX {' '            if out.last().is_some_and(|f| f.place == In::Packages) { out.pop(); } else if out.len() > FILES_MAX { // knife' \
   every_file_that_can_change_a_result_counts
# TB41 a name is looked for in the wrong folder first
wr '            let here = of_go().or_else(|| ours(&f, &at, &croot));' '            let here = of_go().or_else(|| ours(&f, root, &croot));' \
   a_name_is_looked_for_where_the_command_ran
# TB42 what is missing is not in the list
de '        for l in f.lacks.iter().filter(|l| **l != Lack::Tests || !quiet) {' '        for l in f.lacks.iter().filter(|l| **l == Lack::Tests && !quiet) { // knife' \
   what_nobody_checks_is_in_the_list
# TB43 not everything was looked at, and nobody is told
de '                _ => d.cut = true,' '                _ => {} // knife' what_nobody_checks_is_in_the_list
# TB44 a test command that watches is run
de '    if let Some((n, _, s)) = tests.iter().find(|(_, all, _)| !watches(all)) {' '    if let Some((n, _, s)) = tests.first() { // knife' \
   what_is_missing_is_said_and_nothing_is_made_up
# TB45 a type check that looks at nothing
de '    } else if in_parts {' '    } else if in_parts && false { // knife' what_is_missing_is_said_and_nothing_is_made_up
# TB46 a part whose own checks nobody runs is hidden: by the kind of its check, not by its name
sm '                    [_, run, n] if run == "run" => !over(n),' '                    [_, run, _] if run == "run" => false, // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB47 a line break that hides a part of what is agreed to is not shown
cl '            t if t.is_empty() => c.escape_default().to_string(),' '            t if t.is_empty() => t, // knife' \
   a_long_line_is_not_cut_before_it_is_agreed_to
# TB48 one that did not get its turn is shown as it was before
cl '                p => p.map_or(State::Wait, |p| p.state),' '                p => p.or(h.last.get(id)).map_or(State::Wait, |p| p.state), // knife' \
   what_did_not_get_its_turn_is_shown_as_waiting
# TB49 a word that means nothing to it is passed over
cl '        "detect" | "check" | "show" if !a.rest.is_empty() => {' '        "detect" | "check" | "show" if a.rest.len() > 99 => { // knife' \
   a_folder_it_does_not_know_is_said_and_nothing_is_green
# TB50 the tool says that a test failed, the line hides it, and it passes
sa '    if s.failed {' '    if s.failed && !s.passed && false { // knife' a_failed_test_is_no_pass_whatever_the_line_ends_with
# TB51 the same, all the way through the program
cl2() { python3 -I scripts/knife.py crates/aib-timesave/src/engines.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --test cli "$3"; }
cl2 '            test: *test,' '            test: false, // knife' a_line_that_hides_a_failed_test_does_not_pass_and_lint_is_named
# TB52 a command that was changed on the way is run
cl2 '            if let Err(files) = (self.agreed)() {' '            if let Err(files) = (self.agreed)().or(Ok::<(), String>(())) { // knife' \
   a_command_changed_on_the_way_is_not_run
# TB53 files changed while it ran, and it is all well
ro '            && self.moved.is_empty()' '' \
   files_that_change_while_it_runs_are_said_and_the_results_stand_for_nothing_later
# TB54 a node file with no test in it is one that passed
sa '    if s.node_passed > files {' '    if s.node_passed > files.min(0) { // knife' a_green_end_with_no_test_passed_is_not_a_pass
# TB55 the settings of a site's own plugins are not in what was agreed to
de '            load(&mut out.loaded, &one, &rel);' '            // knife' \
   the_sum_changes_with_a_command_a_line_behind_it_or_a_file_it_loads
# TB56 any app below a Node project is taken for one it made itself
de '                b.native = made.iter().any(|n| dep(&p, n));' '                b.native = made.len() > 1; // knife' \
   what_nobody_checks_is_in_the_list
# TB57 checks of the project that are not run here are not named
cl '    if !others.is_empty() {' '    if others.len() > 99 { // knife' \
   a_line_that_hides_a_failed_test_does_not_pass_and_lint_is_named
# TB58 what is at work is shown as broken off
cl '            let at_work = now && p.is_some_and(|p| p.why.as_deref() == Some("interrupted"));' '            let at_work = false; // knife' \
   a_round_stopped_by_hand_goes_on_where_it_was
# TB59 one whose row in the list is damaged is lost without a word
cl '            .chain(lost.map(|(id, p)| (id, &p.label, Some(p))))' '            .chain(lost.map(|(id, p)| (id, &p.label, Some(p))).take(0))' \
   a_damaged_list_still_shows_what_is_red
# TB60 a tool's own notes count as a change of the project
tr_ '            if NOTE_FILES.iter().any(|n| name.ends_with(n)) {' '            if NOTE_FILES.iter().any(|n| name == *n && n.is_empty()) { // knife' \
   every_file_that_can_change_a_result_counts
# TB61 a plugin that was right counts as wrong
ro ' && r.cannot.is_some() && r.state == State::Bit;' ' && r.cannot.is_some() && r.state != State::NoRun; // knife' \
   a_plugin_that_guessed_wrong_is_named_with_the_check
# TB62 a line that hides its own end, and it passed
dd '    if e.hidden {' '    if e.hidden && !e.test && false { // knife' it_passed_only_when_everything_a_pass_stands_on_is_there
# TB63 a tool nobody knows ended well, and it passed
dd '        Some(Ran::Unknown) => return (State::Unsure, Some("not-counted")),' '        // knife' \
   it_passed_only_when_everything_a_pass_stands_on_is_there
# TB66 not sure counts as passed at the end
rc '            && self.count(State::Bit) == self.total' '            && self.count(State::Bit) + self.count(State::Unsure) == self.total' \
   what_nothing_proves_is_said_to_be_not_sure
# TB67 the hidden end is not handed on to the list
cl3() { python3 -I scripts/knife.py crates/aib-timesave/src/detect.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --test cli "$3"; }
cl3 '                hidden.clone_from(&c.hidden);' '                hidden.clone_from(&None); // knife' \
   what_nothing_proves_is_said_to_be_not_sure
# TB68 a command that goes over some parts counts for all
sm '        if one || w.iter().any(picks) {' '        if w.len() > 99 && (one || w.iter().any(picks)) { // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB69 test files the command cannot find are not said
sm $'        if !f.unreached.is_empty() {\n            f.lacks.push(Lack::Unreached);' $'        if f.unreached.len() > 99 { // knife\n            f.lacks.push(Lack::Unreached);' \
   every_sample_project_is_read_as_it_was_agreed
# TB70 a Gradle part no build names is hidden
sm '        || named(&format!(":{way}"))' '        || !named(&format!(":{way}")) // knife' every_sample_project_is_read_as_it_was_agreed
# TB71 other checks of the project are named only when they are called lint
sm '    words.iter().any(|w| checks.contains(w)) && !words' '    words.contains(&"lint") && !words' every_sample_project_is_read_as_it_was_agreed
# TB73 what a tool writes counts as a change, and nothing is ever green
cl4() { python3 -I scripts/knife.py crates/aib-timesave/src/tree.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave --locked --test cli "$3"; }
cl4 '                    In::Source if !setting(name) && left_out.contains(&rel) => In::Built,' '                    In::Source if setting(name) && left_out.contains(&rel) => In::Built, // knife' \
   an_ordinary_node_project_in_order_is_all_well_each_time
# TB74 somebody's own settings that git leaves out are not counted
tr_ '    name.starts_with(".env") || name.contains(".local")' '    name.contains(".local") // knife' what_a_tool_writes_is_no_change_of_the_project
# TB75 the same bytes at another time count as a change
tr_ '            (Some(a), Some(b)) => a == b,' '            (Some(a), Some(b)) => a == b && self.seen == o.seen, // knife' \
   what_a_tool_writes_is_no_change_of_the_project
# TB76 the folder's name in the line to paste is a command
cl $'    let p = p.display().to_string();\n    if !cfg!(windows) {' $'    let p = p.display().to_string();\n    if cfg!(windows) { // knife' \
   a_folders_name_is_no_command
# TB77 a project outside that a link leads to is passed over without a word
de '                if leads_to_a_project(root, &path.join(n)) {' '                if path.as_os_str().is_empty() && leads_to_a_project(root, &path.join(n)) { // knife' \
   a_link_that_leads_to_a_project_outside_is_said
# TB78 cargo's and yarn's settings above a part are not in what was agreed to
de '    loaded.extend(LOADED_BELOW.iter().filter(there).map(|n| below(rel, n)));' '    let _ = there; // knife' \
   the_sum_changes_with_a_command_a_line_behind_it_or_a_file_it_loads
# TB79 a file that did not load is no failure
sa $'        s.failed |= before(l, "failed") > Some(0);\n    } else if l.starts_with("Errors  ")' $'        s.passed |= before(l, "failed") > Some(0);\n    } else if l.starts_with("Errors  ")' \
   a_failed_test_is_no_pass_whatever_the_line_ends_with
# TB80 one tool found no test, another passed, and nobody is told
dd '        Some(Ran::Part) => return (State::Unsure, Some("one-found-none")),' '        // knife' \
   it_passed_only_when_everything_a_pass_stands_on_is_there
# TB81 a tool that is not there is a failed test
dd '    e.code.is_some() && nothing_ran && said()' '    e.code.is_none() && nothing_ran && said() // knife' \
   it_passed_only_when_everything_a_pass_stands_on_is_there
# TB82 a test that failed is hidden behind a tool that is not there
dd 'Ran::Failed | Ran::Some);' 'Ran::Some);' it_passed_only_when_everything_a_pass_stands_on_is_there
# TB86 what npm runs before and after a script is not looked at
sm '        more.retain(|n| around && line_of(p, n).is_some());' '        more.retain(|n| n.is_empty()); // knife' every_sample_project_is_read_as_it_was_agreed
# TB88 a type check that looks at nothing, by the project's own line
sm '    if in_parts && !well {' '    if in_parts && !well && own_line.is_none() { // knife' every_sample_project_is_read_as_it_was_agreed
# TB89 browser tests with no script are not named
sm '        if set && !used.iter()' '        if !set && !used.iter()' every_sample_project_is_read_as_it_was_agreed
# TB90 tests in Python with nothing that says how they run are not in the list
sm '            if !out.found.iter().any(kept) {' '            if out.found.iter().filter(|f| kept(f)).count() > 99 { // knife' every_sample_project_is_read_as_it_was_agreed
# TB91 a password in an address is shown
ru '                    out.push_str(&format!("{name}:***@{host}"));' '                    out.push_str(&format!("{name}{own}@{host}")); // knife' \
   the_end_of_what_it_said_speaks_of_what_went_wrong
# TB92 how many tests were left out is not said
cl $'    if r.left_out > 0 {\n        let n' $'    if r.left_out > 99 {\n        let n' \
   left_out_tests_and_missing_tools_are_said_for_what_they_are
# TB96 a type check by the same file that only names parts
sm '"" | "." | "tsconfig.json"' '"" | "."' every_sample_project_is_read_as_it_was_agreed
# TB97 a part with no script of that name is gone past, and nobody says so
sm $'                    // a part with no script of that name is gone past\n                    _ => true,' $'                    // a part with no script of that name is gone past\n                    _ => false, // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB98 a test that says "not found" is a tool that is not there
dd '        (shell && l.ends_with("not found")' '        (l.ends_with("not found")' it_passed_only_when_everything_a_pass_stands_on_is_there
# TB99 a red one shows the sums, not what went wrong
ru 'for l in lines.iter().filter(|l| !is_sum(l)) {' \
   'for l in lines.iter() {' \
   the_end_of_what_it_said_speaks_of_what_went_wrong
# TB100 what did not pass the last time is first only when ① is on
ro '        out[at..].sort_by_key(|n| !items[*n].red_before());' \
   '        out[at..].sort_by_key(|n| !(items[*n].red_before() && !o.rank.is_empty())); // knife' \
   every_combination_runs_every_item_and_ends_as_without_plugins
# TB101 seconds that would not run are added up, though others ran beside them
sv '        let lanes = lanes.min(b.len()).max(1);' '        let lanes = lanes.min(1).max(1); // knife' \
   what_would_have_been_over_anyway_saves_nothing
# TB102 what is shown of ④ is counted from the start, not after ③
sv '            (two - all, len(true, true, false) - all),' '            (none - len(false, false, true), len(true, true, false) - all), // knife' \
   two_that_help_each_other_are_not_counted_twice
# TB106 one peak is the usual time
sv '    let mut v: Vec<f64> = fit.take(3).map(|(s, _)| *s).collect();' '    let mut v: Vec<f64> = fit.take(1).map(|(s, _)| *s).collect(); // knife' \
   a_usual_time_is_no_peak_and_what_a_tool_keeps_is_not_counted
# TB107 a round in which ③ could know nothing is one in which it saved nothing
sv '                SHADOW if !t.knows => Saved::none(p, cost, "no-data"),' '                SHADOW if !t.knows => Saved::of(p, cost, 0.0), // knife' \
   what_is_not_known_is_said_and_never_nought
# TB108 an answer that was not used is a merit
sv '                _ if !taken => Saved::of(p, cost, 0.0),' '                // knife' \
   what_is_not_known_is_said_and_never_nought
# TB109 one that took its time and was dropped cost nothing
at '            if matches!(h, Heard::Taken(_) | Heard::Dropped(..)) {' '            if matches!(h, Heard::Taken(_)) { // knife' \
   stuck_plugins_cost_the_budget_once_and_no_more
# TB122 a knife engine is said to keep our order
sv '                GRADE if !t.in_order => Saved::none(p, cost, "own-order"),' \
   '                // knife' \
   what_is_not_known_is_said_and_never_nought
# TB123 what never got its turn is taken as well
sv '    Some((first(without, true)? - is, known.then_some(most)))' \
   '    Some((first(without, false)? - is, known.then_some(most))) // knife' \
   sooner_is_only_about_a_new_red_and_says_both_ends
# TB124 a time nobody saw is made up
sv '    Some((first(without, true)? - is, known.then_some(most)))' \
   '    Some((first(without, true)? - is, Some(most).filter(|_| known || !known))) // knife' \
   sooner_is_only_about_a_new_red_and_says_both_ends
# TB125 what a tool keeps is a merit of ③
sv '    let fit = past.iter().filter(|(_, again)| *again || !cached);' \
   '    let fit = past.iter().filter(|(_, again)| *again || !cached || true); // knife' \
   a_usual_time_is_no_peak_and_what_a_tool_keeps_is_not_counted
# TB126 the same, on the way from a round
ro '        let then = |n: usize| usually(n, self.items[n].cached);' \
   '        let then = |n: usize| usually(n, false); // knife' \
   what_is_written_down_is_what_the_round_was
# TB127 a wrong guess of ③ is a merit
ro '                            same: r.same && bit,' \
   '                            same: r.same, // knife' \
   what_is_written_down_is_what_the_round_was
# TB128 a wrong guess of ② is a merit
ro '                            cannot: r.cannot.is_some() && !bit,' \
   '                            cannot: r.cannot.is_some(), // knife' \
   what_is_written_down_is_what_the_round_was
# TB129 checks that ran beside each other are laid out one after another
ro '            lanes: self.engine.at_once(),' \
   '            lanes: 1, // knife' \
   what_is_written_down_is_what_the_round_was
# TB130 ③ is said to know what a changed project read
ro '            knows: self.again || self.rows.iter().any(|r| r.same),' \
   '            knows: true, // knife' \
   what_grade_showed_sooner_is_what_was_left_to_run_without_it
# TB131 what never got its turn is taken for green
ro '            s if !s.ended() => Red::Unknown,' \
   '            // knife' \
   what_grade_showed_sooner_is_what_was_left_to_run_without_it
# TB132 what never got its turn took no time
ro '                false => usually(n, false).unwrap_or(0.0),' \
   '                false => 0.0, // knife' \
   what_grade_showed_sooner_is_what_was_left_to_run_without_it
# TB133 a run that did not come to its end says how long it takes
le '            let whole = !matches!(past.state, State::NoRun | State::Reused);' \
   '            let whole = past.state != State::Reused; // knife' \
   how_long_it_took_is_kept_newest_first_and_only_of_whole_runs
# TB134 nothing had changed, though files moved while it ran
le '            past.again = false;' \
   '            // knife' \
   how_long_it_took_is_kept_newest_first_and_only_of_whole_runs
# TB135 a file in a folder with commands of its own is the upper one's too
ru '        let near = near.max_by_key(|d| d.len());' \
   '        let near = near.min_by_key(|d| d.len()); // knife' \
   a_command_is_about_the_changed_files_nearest_to_it
# TB138 a pipe or a list is a plain line
sl '            '"'"'`'"'"' | '"'"';'"'"' => return bad(n),' \
   '            '"'"'`'"'"' => return bad(n), // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB139 `|| exit 0` is taken for one that says it
sl 'if !exit || code == 0 || w.next().is_some() {' \
   'if !exit || w.next().is_some() {' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB140 a command inside a command is not said by its mark
sl '            '"'"'$'"'"' if matches!(at(n + 1), '"'"'('"'"' | '"'"'\'"'"''"'"' | '"'"'"'"'"') => return no("$("),' \
   '            // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB141 a single quote is read with the marks of a double one
sl '                        Some('"'"'\\'"'"') if x == '"'"'"'"'"' && matches!(at(n + 1), '"'"'"'"'"' | '"'"'\\'"'"') => {' \
   '                        Some('"'"'\\'"'"') => { // knife' \
   a_plain_line_tells_the_truth
# TB144 a script npm runs is not looked at
sl $'        if self.project.lines(&to, n).is_some() {\n            return self.script(&to, n);' \
   $'        if self.project.lines(&to, n).is_some() {\n            return Ok(()); // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB145 the scripts of the parts are not looked at
sl $'                    found += usize::from(d != dir);\n                    self.script(d, n)?;' \
   '                    found += usize::from(d != dir); // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB146 no part has the script, and that is well
sl '        when(found > 0 || some, &word)' \
   '        when(found > 0 || some || names.len() == 1, &word) // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB147 what a task wants first is not looked at
sl $'        all.extend(more);\n        if all.len() == was {' \
   $'        all.extend(more.into_iter().filter(String::is_empty)); // knife\n        if all.len() == was {' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB149 a pattern that names no script is plain
sl '        when(!all.is_empty() && rest.chars().all(|c| c == '"'"'*'"'"'), name)?;' \
   '        when(rest.chars().all(|c| c == '"'"'*'"'"'), name)?; // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB150 what c8 starts is not looked at
sl '                w => self.inner(w, dir),' \
   '                w => when(!w.is_empty(), dir), // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB151 a program that starts others is plain
sl '                alone(&t, x)?;' \
   '                // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB152 what `node -e` holds is not looked at
sl $'                    return alone(value()?, flag)\n' \
   $'                    return value().map(|_| ()).map_err(str::to_owned) // knife\n' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB153 `node x.js --test` is taken for the test runner
sl $'        let mut w = w.iter();\n        while let Some(x) = w.next() {\n            let (flag, value) = x.split_once(\'=\').map_or((*x, None), |(a, b)| (a, Some(b)));\n            let mut value' \
   $'        if w.contains(&"--test") { return Ok(()); } // knife\n        let mut w = w.iter();\n        while let Some(x) = w.next() {\n            let (flag, value) = x.split_once(\'=\').map_or((*x, None), |(a, b)| (a, Some(b)));\n            let mut value' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB154 `cd` leads anywhere
sl '                at.pop().ok_or(to)?;' \
   '                at.pop(); // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB155 what a setting in front turns is not seen
sl '                if x.split_once('"'"'='"'"').is_some_and(|(n, _)| turns(n)) {' \
   '                if x.split_once('"'"'='"'"').is_some_and(|(n, _)| turns(n) && n.is_empty()) { // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB158 the lines before and after a script are not looked at
sm '            for n in [format!("pre{name}"), format!("post{name}")] {' \
   '            for n in [format!("-{name}")] { // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB159 a package of its own is a tool
sm '                return !own.iter().any(|o| v.starts_with(o));' \
   '                return !own.is_empty() || v.is_empty(); // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB160 only the packages of the part itself count
sm '        let all = from.ancestors().take(depth + 1);' \
   '        let all = from.ancestors().take(depth.min(0) + 1); // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB163 a line that only talks checks types
sm $'        .filter(|(_, all, _)| !only_talks(all))\n        .map(|(n, _, s)| run(Job::Types, n, s))' \
   '        .map(|(n, _, s)| run(Job::Types, n, s)) // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB164 ① is not told what a change is in
ro '    touch(&mut items, &here.changed);' \
   '    touch(&mut items, &[]); // knife' \
   the_part_that_was_changed_runs_first
# TB165 a round whose files moved is one to judge by
ro '        Some("files-moved")' \
   '        None // knife' \
   files_that_change_while_it_runs_are_said_and_the_results_stand_for_nothing_later
# TB166 a tool nobody knows is plain
sl 'when(asked && self.project.package(dir, name), n)' \
   'when(asked || name.is_empty(), n)' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB167 a package that starts others is one like another
sl 'if STARTERS.contains(&bin.unwrap_or(n)) {' \
   'if n.is_empty() {' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB169 the lines of a target of nx are not looked at
sl '                ("command", Value::String(l)) => line(l)?,' \
   '                ("command", Value::String(l)) => _ = l, // knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB170 a target of nx runs from the top whatever it says
ss '                Some(c) => join(dir, &c.replace("{projectRoot}", d))?,' \
   '                Some(_) => dir.to_owned(), // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB171 the script a target of nx names is not looked at
ss '                ("script", Value::String(n)) => self.script(d, n)?,' \
   '                // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB172 nx that finds nothing of the name is plain
sl 'when(found || plugins.is_some_and(|p| !p.is_empty()), names[0])' \
   'when(found || !names.is_empty(), names[0])' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB173 what the parts of turbo want first is not read
ss $'        dirs.insert(0, dir.to_owned());\n' \
   $'        dirs = vec![dir.to_owned()]; // knife\n' \
   every_sample_project_is_read_as_it_was_agreed
# TB174 a flag npm may take a word with is passed over
sl $'                x if x.starts_with(\'-\') => return no(x),\n                _ if words.is_empty()' \
   $'                x if x.starts_with(\'-\') => {} // knife\n                _ if words.is_empty()' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB175 scripts that call each other are gone into for ever
sl $'        if self.deep.get() > DEEP {\n            return no(name);' \
   $'        if self.deep.get() > 0 {\n            return no(name);' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB176 a script of the same name in another folder is taken for seen
sl '.insert((dir.into(), name.into()))' \
   '.insert((String::new(), name.into()))' \
   what_is_looked_at_once_is_known_by_its_folder_too
# TB177 a chain of tools without an end is gone down
sl $'        if self.deep.get() > DEEP {\n            return no(w.first()' \
   $'        if self.deep.get() > usize::MAX - 1 {\n            return no(w.first()' \
   what_is_looked_at_once_is_known_by_its_folder_too
# TB178 a program of the project that is linked among the packages is one
de '                    return Some(far(&bin).unwrap_or(false));' \
   '                    return Some(true); // knife' \
   an_own_program_linked_among_the_packages_is_no_package
# TB179 what a small file in .bin starts is not looked at
de '(!to.is_empty()).then(|| to.iter().all(|x| *x))' \
   '(!to.is_empty()).then_some(true)' \
   an_own_program_linked_among_the_packages_is_no_package
# TB180 npm told to leave out what stands before
sm $'    of.left_out = left_out;\n' \
   $'    of.left_out = left_out.filter(String::is_empty);\n' \
   every_sample_project_is_read_as_it_was_agreed
# TB181 npm told to use another shell
sm 'hidden.or(shell.as_ref().map(' \
   'hidden.or(None::<&String>.map(' \
   every_sample_project_is_read_as_it_was_agreed
# TB182 yarn 2 is said to run what stands before
sm $'    of.around = !berry;\n' \
   $'    of.around = tool == "yarn" || !berry;\n' \
   every_sample_project_is_read_as_it_was_agreed
# TB183 told to end well by a word of its own
sl '        if let Some(x) = rest.iter().find(|x| soft(x)) {' \
   '        if let Some(x) = rest.iter().find(|x| soft(x) && x.is_empty()) {' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB184 what stands after the words of a tool is not looked at
sl 'if let Some(x) = hands_on(rest).filter(|_| !bin.is_some_and(|b| KNOWN.contains(&b)))' \
   'if let Some(x) = hands_on(rest).filter(|_| n.is_empty())' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB185 what is run when a tool went well is not looked at
sl '                if let Some(x) = flags.clone().find(then) {' \
   '                if let Some(x) = flags.clone().find(|x| then(x) && x.is_empty()) {' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB186 a flag that is not known is one that takes no word
sl $'            x if x.starts_with(\'-\') => return no(x),\n            _ => return Ok(w),' \
   $'            x if x.starts_with(\'-\') => rest, // knife\n            _ => return Ok(w),' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB187 a flag of node that is not known takes no word
sl 'when(known || x.contains('"'"'='"'"'), x)?;' \
   'when(known || !x.is_empty(), x)?;' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB188 cargo starts whatever it is told
sl $'                let n = rest.iter().find(|x| !x.starts_with(\'+\')).unwrap_or(name);\n                when(own.contains(n), n)' \
   $'                let n = rest.iter().find(|x| !x.starts_with(\'+\')).unwrap_or(name);\n                when(own.contains(n) || n != name, n)' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB190 pnpm told after the name is not heard
sl 'if let Some(x) = near.find(ours).filter(|_| tool == "pnpm") {' \
   'if let Some(x) = near.find(ours).filter(|_| tool == "npm") {' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB191 what npm runs around an install is not looked at
ss '        then.try_for_each(|n| self.script(dir, n))' \
   '        then.try_for_each(|n| when(!n.is_empty(), n))' \
   every_sample_project_is_read_as_it_was_agreed
# TB192 composer asked from npm is looked up in the wrong file
ss $'            _ if !self.project.composer() => no("composer"),\n' \
   '' \
   every_sample_project_is_read_as_it_was_agreed
# TB193 npm asked from composer is looked up in the wrong file
ss $'            // its scripts are in the other file\n            return no(tool);' \
   '            // knife' \
   every_sample_project_is_read_as_it_was_agreed
# TB194 a form of a pattern that is not read names nothing
sm $'            if p.contains([\'{\', \'}\', \'#\', \'?\', \'[\', \']\', \'(\', \'\\\\\', \'$\']) {\n                return None;' \
   $'            if p.contains([\'{\', \'}\', \'#\', \'?\', \'[\', \']\', \'(\', \'\\\\\', \'$\']) {\n                continue;' \
   every_sample_project_is_read_as_it_was_agreed
# TB195 an empty line ends the list of pnpm
sm 'take_while(|l| l.is_empty() || l.starts_with(['"'"'-'"'"', '"'"'#'"'"']))' \
   'take_while(|l| l.starts_with(['"'"'-'"'"', '"'"'#'"'"']))' \
   every_sample_project_is_read_as_it_was_agreed
# TB196 words beside a pattern of pnpm are part of it
sm 'None => l.split(" #").next().unwrap_or("").trim().to_owned(),' \
   'None => l.to_owned(),' \
   every_sample_project_is_read_as_it_was_agreed
# TB197 a folder that is not seen whole is one without parts
de $'                    if d.cut {\n                        return None;\n                    }\n                    if deep' \
   $'                    if d.cut {\n                        continue;\n                    }\n                    if deep' \
   parts_that_are_not_all_seen_are_not_known
# TB198 a part that is a link is left out in silence
de $'                            if d.path.join(n).is_dir() {\n                                return None;\n                            }' \
   '                            // knife' \
   parts_that_are_not_all_seen_are_not_known
# TB201 a tool that is not there is a failure of the project
dd '    let lost = |l: &str| lost(l) || first(l);' \
   '    let lost = |l: &str| lost(l) || first(l) && l.is_empty();' \
   it_passed_only_when_everything_a_pass_stands_on_is_there
# TB202 a test that is only planned has failed
sa 'let left = name.contains(" # TODO") || name.contains(" # SKIP");' \
   'let left = name.contains(" # SKIP");' \
   the_tests_that_failed_are_named_as_their_tool_names_them
# TB203 the file a test is in is named as one that failed
sa '        all.retain(|n| !is_file(n));' \
   '        // knife' \
   the_tests_that_failed_are_named_as_their_tool_names_them
# TB204 what went wrong is gone when it is looked at later
cl 'for t in &p.last_lines {' \
   'for t in p.last_lines.iter().take(0) {' \
   a_projects_own_commands_run_only_after_a_person_saw_them_and_again_when_changed
# TB205 a line of node that says why is one of its sums
ru $'        " !== ",\n' \
   '' \
   the_end_of_what_it_said_speaks_of_what_went_wrong
# TB206 a name that yarn may take for its own is the script
ss 'if tool != "npm" && !run && TAKEN.contains(&n) {' \
   'if tool == "npm" && !run && TAKEN.contains(&n) {' \
   every_sample_project_is_read_as_it_was_agreed
# TB207 a tool called by its way is another tool
sl '    p.strip_prefix("node_modules/.bin/").unwrap_or(x)' \
   '    p.strip_prefix("node_modules/.bin/ ").unwrap_or(x)' \
   a_plain_line_tells_the_truth
# TB208 one started by its file is not looked through
sl 'if let Some(n) = own.iter().find(|n| SEEN_THROUGH.contains(n)) {' \
   'if let Some(n) = own.iter().find(|n| n.is_empty() && SEEN_THROUGH.contains(n)) {' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB209 a starter started by its file is plain
sl 'when(!own.iter().any(|n| STARTERS.contains(n)), own[1])?;' \
   '// knife' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB210 what a program loads is not looked at
sl '                self.loads(name, &file, t)' \
   $'                let _ = (file, t); // knife\n                Ok(())' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB211 nx has no defaults by what does the work
ss '                lists.chain(t.get("executor"))' \
   '                lists.chain(None)' \
   every_sample_project_is_read_as_it_was_agreed
# TB212 yarn 4 is said to run what stands before in a part
sm 'let berry = (self.berry && !dir.is_empty())' \
   'let berry = (self.berry && dir.is_empty())' \
   every_sample_project_is_read_as_it_was_agreed
# TB213 pnpm told to leave out what stands before
sm 'filter(|v| pnpm && v == "false");' \
   'filter(|v| !pnpm && v == "false");' \
   every_sample_project_is_read_as_it_was_agreed
# TB214 the tests of a part of nx are said to be lost
sm '.retain(|n| !nx_reaches(d, Path::new(n), &names, guesses));' \
   '.retain(|n| !nx_reaches(d, Path::new(n), &names, guesses) || !n.is_empty());' \
   every_sample_project_is_read_as_it_was_agreed
# TB215 a build that speaks of an error is well
dd '        _ if speaks_of_errors(e.output, e.test) => {' \
   '        _ if e.hidden && speaks_of_errors(e.output, e.test) => {' \
   it_passed_only_when_everything_a_pass_stands_on_is_there
# TB216 an error in a sum is not heard
sa 'l.starts_with("Found ") && errors(l)' \
   'l.starts_with("Found ") && !errors(l)' \
   a_build_that_speaks_of_an_error_is_heard
# TB217 the words of a test are taken for those of the build
sa $'            || !test\n                && (some' \
   $'            || (test || !test)\n                && (some' \
   a_build_that_speaks_of_an_error_is_heard
# TB218 a name on several lines is only its first
sa '            name = format!("{name} {}", next.trim().trim_end_matches('"'"':'"'"'));' \
   '            // knife' \
   the_tests_that_failed_are_named_as_their_tool_names_them
# TB219 a place that a test that passed names is where it went wrong
wr 'if well.iter().any(|w| l.trim_start().starts_with(w)) {' \
   'if well.iter().all(|w| l.trim_start().starts_with(w)) {' \
   a_name_said_in_a_part_is_found_there_and_one_in_two_parts_is_not
# TB220 a name that two parts have is the first of them
wr '            if one.is_some() && out.is_some() {' \
   '            if one.is_some() && out.is_some() && f.is_empty() {' \
   a_name_said_in_a_part_is_found_there_and_one_in_two_parts_is_not
# TB221 what jest says twice is said twice
ru 'if !call && !told.contains(&l) {' \
   'if !call {' \
   the_end_of_what_it_said_speaks_of_what_went_wrong
# TB222 what the test says itself is not said
ru 'return own.clone().into_iter().chain(all).take(2).collect();' \
   'return all.take(2).collect();' \
   the_end_of_what_it_said_speaks_of_what_went_wrong
# TB223 a part of nx with no such target is taken for tested
sm 'names.iter().any(has) || guesses' \
   'names.iter().any(has) || !names.is_empty() || guesses' \
   every_sample_project_is_read_as_it_was_agreed
# TB224 a word after a value of pnpm is part of it
sm 'v.split(" #").next().unwrap_or(v)' \
   'v.split(" # ").last().unwrap_or(v)' \
   every_sample_project_is_read_as_it_was_agreed
# TB225 a name after `import` is not looked for as a file
sl 'for path in names.chain([from.clone()]) {' \
   'for path in names.take(0).chain([from.clone()]) {' \
   a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen
# TB226 what a test wrote is taken for the reason
sa '        if own == "● Console" || starts(' \
   '        if own.is_empty() && starts(' \
   what_a_test_wrote_while_it_ran_is_no_reason
# TB227 a file of go is looked for at the top only
wr 'let here = of_go().or_else(|| ours(&f, &at, &croot));' \
   'let here = ours(&f, &at, &croot).or_else(of_go);' \
   a_name_said_in_a_part_is_found_there_and_one_in_two_parts_is_not
# TB228 a password in a line is shown
ru 'if !value.is_empty() && secret.iter().any(|s| up.ends_with(s)) {' \
   'if !value.is_empty() && secret.iter().all(|s| up.ends_with(s)) {' \
   the_end_of_what_it_said_speaks_of_what_went_wrong
