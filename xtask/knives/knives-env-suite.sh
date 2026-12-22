#!/usr/bin/env bash
# aib-xtask env-check and suite-run knives (DESIGN-env-check r2 §8, DESIGN-disk-batch r2 §8), with the two pure
# parts in aib-knife they stand on. ES = the check becomes looser, EB = it becomes stricter than it says (R26).
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh). Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ke() { python3 -I scripts/knife.py xtask/src/env_check.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked --bin aib-xtask "env_check::tests::$3"; }
ks() { python3 -I scripts/knife.py xtask/src/suite_run.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked --bin aib-xtask "suite_run::tests::$3"; }
kd() { python3 -I scripts/knife.py xtask/src/date_scan.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked --bin aib-xtask "date_scan::tests::$3"; }
kr() { python3 -I scripts/knife.py crates/aib-knife/src/room.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-knife --locked --lib "room::tests::$3"; }
kn() { python3 -I scripts/knife.py crates/aib-knife/src/needs.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-knife --locked --lib "needs::tests::$3"; }

# ── the environment ──
# ES1 a required item that was not measured passes
ke '        self.required && !matches!(self.state, State::Ok | State::NotHere)' \
   '        self.required && !matches!(self.state, State::Ok | State::NotHere | State::Unknown)' \
   the_repository_is_the_commit_asked_for_and_clean
# ES2 another commit is taken for the one asked for; ES3 a hidden change is not seen
ke '        (Some(c), Some(h)) => Some(c == h),' '        (Some(c), Some(h)) => Some(c.len() == h.len()),' \
   the_repository_is_the_commit_asked_for_and_clean
ke '        (Some(c), Some(h)) => Some(c == 0 && h == 0),' '        (Some(c), Some(_)) => Some(c == 0),' \
   the_repository_is_the_commit_asked_for_and_clean
# ES4 a run that ignores INT counts as one in the front
ke '    let background = [f.hup_ignored, f.int_ignored, f.orphan];' \
   '    let background = [f.hup_ignored, Some(false), f.orphan];' \
   a_terminal_or_a_run_in_the_background_does_not_start
# ES5 the line for open files falls to 256; EB5 it rises
ke 'State::of(f.files.map(|(soft, _)| soft >= 4096))' 'State::of(f.files.map(|(soft, _)| soft >= 256))' \
   open_files_and_priority_stand_on_their_line
ke 'State::of(f.files.map(|(soft, _)| soft >= 4096))' 'State::of(f.files.map(|(soft, _)| soft >= 8192))' \
   open_files_and_priority_stand_on_their_line
# ES6 a lowered priority passes
ke '        State::of(f.nice.map(|n| n == 0)),' '        State::of(f.nice.map(|n| n >= 0)),' \
   open_files_and_priority_stand_on_their_line
# ES7 a git variable passes; EB7 every cargo variable stops it
ke '        State::of(Some(git.is_empty())),' '        State::of(Some(true)),' \
   a_git_variable_stops_every_use_and_only_its_name_is_said
ke '    let git = names(f, |n| n.starts_with("GIT_"));' \
   '    let git = names(f, |n| n.starts_with("GIT_") || n.starts_with("CARGO"));' \
   a_git_variable_stops_every_use_and_only_its_name_is_said
# ES8 a lease that ran out, or another run's, passes
ke '            (_, Lease::Other | Lease::RanOut) => State::Bad,' '            (_, Lease::Other | Lease::RanOut) => State::Ok,' \
   the_machine_is_ours_alone_and_we_hold_its_lease
ke '            if ours.is_none() || run != ours {' '            if ours.is_some() && run != ours {' \
   a_lease_counts_only_when_it_is_ours_and_in_time
# EB9 the cargo that started this one is taken for another
ke '        .filter(|(pid, _)| !own.contains(pid))' '        .filter(|(pid, _)| **pid != me)' \
   our_own_cargo_is_not_another_one
# ES10 only the user number says who is root
ke '        (Some(true), _) | (_, Some(true)) => Some(false),' '        (Some(true), _) => Some(false),' \
   root_does_not_pass_by_its_number_or_by_what_it_can_read
# ES11 an older git; ES12 less room than 60 GB; EB12 the same line for a knife round
ke '.all(|(_, v)| v.is_some_and(|v| v >= [2, 40, 0])),' '.all(|(_, v)| v.is_some_and(|v| v >= [2, 39, 0])),' \
   both_gits_and_the_pinned_rust_are_needed
ke '            For::Suite => room::SUITE_START,' '            For::Suite => room::SUITE_START - 1,' \
   a_suite_starts_with_60_gb
ke '            For::Knife => room::FLOOR + room::KNIFE_ROOT,' '            For::Knife => room::SUITE_START,' \
   a_suite_starts_with_60_gb
# ES12b a script in front of git passes for git
ke '        } else if f.plain_git == Some(false) {' '        } else if f.plain_git == Some(false) && f.gits.is_empty() {' \
   both_gits_and_the_pinned_rust_are_needed
# ES13 a variable that switches tests off passes
ke '            "CARGO_PROFILE_",' '' \
   a_variable_that_changes_results_stops_a_suite_and_a_knife_round
ke '            && !only_where.contains(&name))' '            && !(only_where.contains(&name) && name.is_empty()))' \
   a_variable_that_changes_results_stops_a_suite_and_a_knife_round
# ES14 the warning before midnight is gone; ES15 a name with brackets hides the priority
ke '            (Some(c), _) if to_midnight(c) < 30 => State::Bad,' '            (Some(c), _) if to_midnight(c) < 1 => State::Bad,' \
   the_time_is_the_systems_and_midnight_is_warned_30_minutes_before
ke "    stat[stat.rfind(')')? + 1..]" "    stat[stat.find(')')? + 1..]" \
   what_the_system_prints_is_read_as_it_is
# ES16 the key forgets who ran it; ES17 a change while it ran is not said; ES18 a private name is written
ke '        "not_root": not_root(f)?,' '        "not_root": not_root(f).is_some(),' \
   the_key_leaves_out_times_and_sizes_and_keeps_what_changes_results
ke '    same("priority", before.nice == after.nice);' '    same("priority", before.nice.is_some() == after.nice.is_some());' \
   a_change_while_it_ran_is_said
ke '            .any(|t| t.eq_ignore_ascii_case(w))' '            .all(|t| t.eq_ignore_ascii_case(w))' \
   a_private_name_is_not_written
# ES18b a run whose connection went, or that got company, stays fit; EB18b the disk the build is on counts
ke '        .filter(|a| a.fails() && a.id != "E13")' '        .filter(|a| a.fails() && a.id != "E13" && a.id != "E3")' \
   a_change_while_it_ran_is_said
ke '        .filter(|a| a.fails() && a.id != "E13")' '        .filter(|a| a.fails())' \
   a_change_while_it_ran_is_said
# ES19 a call without its commit goes on
ke '    if commit.is_none() && want != For::Build {' '    if commit.is_none() && want == For::Build {' \
   a_call_without_its_commit_is_a_bad_call
# ES20 dates after today are not looked at; ES21 product code is said as if it were a test
kd 'pub const AFTER: i64 = 60;' 'pub const AFTER: i64 = 0;' only_test_code_near_today_is_said
kd '    let at = text.find("#[cfg(test)]")?;' '    let at = text.find("#[cfg(test)]").map(|_| 0)?;' only_test_code_near_today_is_said

# ── the suite in groups ──
# SG1 a target of a kind not known is left out without a word
ks '                other => return Err(format!("{at}: kind {other:?} is not one this accounts for")),' \
   '                _ => continue,' \
   every_target_is_counted_or_refused
# SG2 a target that needs a feature, which cargo leaves out, is counted as run
ks '                    .is_some_and(|f| !f.is_empty())' '                    .is_some_and(|f| f.is_empty())' \
   every_target_is_counted_or_refused
# SG3 one package at a time: another program than the whole suite tests
ks '        .args(["test", "--workspace", "--locked", "--no-fail-fast"])' \
   '        .args(["test", "-p", "a", "--locked", "--no-fail-fast"])' \
   a_group_is_the_whole_workspace_and_a_name_is_every_target_of_it
# SG4 nothing measured counts as room enough
ks $'        return 1;\n    };\n    let one' $'        return GROUP_MAX;\n    };\n    let one' \
   a_group_grows_only_with_what_was_measured
# SG5 what a test itself prints is read as a result
ks '        .position(|l| *l == "successes:" || *l == "failures:")' \
   '        .position(|l| *l == "failures:")' \
   results_are_read_before_the_tests_own_output
# SG6 one on the list that did not run is green; SG7 one that ran twice is not said; SG8 one not on the list
ks '            (None, None) => End::NotRun,' '            (None, None) => End::Ok,' \
   the_list_and_the_run_are_the_same_names
ks '    let inside = more.len() <= p.inner;' '    let inside = true;' \
   the_list_and_the_run_are_the_same_names
ks '    for name in p.did.keys().filter(|n| !listed.contains(*n)) {' \
   '    for name in p.did.keys().filter(|n| n.is_empty() && !listed.contains(*n)) {' \
   the_list_and_the_run_are_the_same_names
# SG9 a program that ended with no result line; SG10 tests filtered out
ks '            None => wrong.push(format!("{target}: ended without its result line")),' \
   '            None => {}' \
   a_program_that_ended_early_or_left_some_out_does_not_add_up
ks '            Some([_, _, _, _, out]) if out != 0 => {' '            Some([_, _, _, _, out]) if out > 9 => {' \
   a_program_that_ended_early_or_left_some_out_does_not_add_up
# SG11 a green test whose need is not there stays green
ks '            (Some(n), d) => End::Env(n.to_owned(), d),' \
   '            (Some(n), d) if d != Some(Did::Ok) => End::Env(n.to_owned(), d), (Some(_), _) => End::Ok,' \
   a_need_that_is_not_there_takes_green_and_red_alike
# SG12 a green test that said it skipped is green
ks '            (None, Some(Did::Ok)) if p.skipped.contains(name) => End::SaidSkip,' '' \
   the_list_and_the_run_are_the_same_names
# SG13 a missing need, SG14 a run in groups, exits 0; EB14 a whole fit run does not
ks '        n(self.env, "env");' '        n(0, "env");' nothing_but_an_all_green_fit_run_exits_0
ks '            3 * u8::from(!self.why_not().is_empty())' '            0' nothing_but_an_all_green_fit_run_exits_0
ks '            3 * u8::from(!self.why_not().is_empty())' '            3' nothing_but_an_all_green_fit_run_exits_0
ks '        tally.not_evidence.push("in_groups".into());' '        let _ = &mut tally;' \
   in_groups_every_test_runs_once_and_it_is_no_evidence
# SG15 an unfit environment starts without --early
ks '    if !failed.is_empty() && !a.early {' '    if !failed.is_empty() && !a.early && a.floor > 0 {' \
   an_unfit_environment_does_not_start_without_early
# SG16 a file of a shared build folder is deleted; SG17 a link is followed
ks '    (target.starts_with(&tree) && target != tree && real.starts_with(&target) && in_deps)' \
   '    (target != tree && real.starts_with(&target) && in_deps)' \
   only_a_plain_test_program_of_this_tree_may_be_deleted
# SG18 a red test's full disk is passed over; EB18 a green one's stops the run
ks '            green = true;' '            green = false;' a_green_test_may_print_a_full_disk_and_a_red_one_may_not
ks $'            green = false;\n        }\n        if !green' $'            green = l == "failures:";\n        }\n        if !green' \
   a_green_test_may_print_a_full_disk_and_a_red_one_may_not
# SG19 the floor can be lowered
ks '            "--floor-gb" => floor = room::FLOOR.max(gb()?.saturating_mul(room::GIB)),' \
   '            "--floor-gb" => floor = gb()?.saturating_mul(room::GIB),' \
   the_floor_goes_only_up_and_the_record_is_outside_the_tree
# SG20 a target that did not build is passed over
ks $'                self.wrong(&format!(\n                    "{}: did not build or gave no list, none of its tests ran",' \
   $'                println!("{}", format!(\n                    "{}: did not build or gave no list, none of its tests ran",' \
   a_target_that_does_not_build_has_run_nothing
# SG21 a program that ends badly after its green line hides behind another red
ks '            if !one.is_some_and(|t| told.contains(t)) {' '            if told.is_empty() && !one.is_some_and(|t| told.contains(t)) {' \
   a_program_that_ends_badly_after_its_green_line_is_said_beside_another_red
# SG22 a red that prints the words of a full disk is run again until it is green
ks '        let full = room::after(left.zip(least).map(|(a, b)| a.min(b)), self.a.floor, "");' \
   '        let full = room::after(left.zip(least).map(|(a, b)| a.min(b)), self.a.floor, &outside_green(&text));' \
   a_red_that_prints_a_full_disk_is_not_run_again
# SG23 the tree may change on the way
ks '            if tree.is_none() || tree != self.tree {' '            if tree.is_none() || (self.tree.is_none() && tree != self.tree) {' \
   a_tree_that_changed_on_the_way_stops_it
# SG24 a cut result line is taken as green without the program's own count
ks '        if !cut.is_empty() && passed == ok + cut.len() && listed.len() == p.did.len() + cut.len() {' \
   '        if !cut.is_empty() && passed + ok > 0 {' \
   a_result_line_cut_by_a_child_counts_only_by_the_programs_own_count
ks '    if let Some([passed, 0, _, _, 0]) = p.counts {' '    if let Some([passed, _, _, _, 0]) = p.counts.map(|c| [ok + cut.len(), c[1], c[2], c[3], c[4]]) {' \
   a_result_line_cut_by_a_child_counts_only_by_the_programs_own_count
# SG25 only a line that starts with skip is heard; EB25 every line is
ks '        || [" skipped", "not installed", "not run", "unverified"]' '        || [" skipped", "not run", "unverified"]' a_green_test_that_says_it_did_not_run_is_heard_in_its_own_words
ks '    l.starts_with("skip")' '    !l.is_empty()' a_green_test_that_says_it_did_not_run_is_heard_in_its_own_words
# EB25b `not running` is heard as `not run`
ks '            .any(|(i, _)| !l[i + w.len()..].starts_with(|c: char| c.is_alphanumeric()))' '            .any(|(i, _)| i < l.len())' \
   a_green_test_that_says_it_did_not_run_is_heard_in_its_own_words
# EB7 a child that is the same program again is taken for a second run
ks '    let inside = more.len() <= p.inner;' '    let inside = more.is_empty();' the_list_and_the_run_are_the_same_names
# EB25c what a child echoes is taken for a test of ours
ks '        if listed.contains(&name) {' '        if !name.is_empty() {' the_list_and_the_run_are_the_same_names
# EB7b two lines written at once are taken for a test of a new name; EB24b the first of the two is lost
ks '        Some(n) if !n.contains(" ... ") => (plain(n), did, true),' '        Some(n) if !n.is_empty() => (plain(n), did, true),' \
   the_list_and_the_run_are_the_same_names
ks '                    p.broken.insert(plain(cut).to_owned());' '                    let _ = cut;' \
   a_result_line_cut_by_a_child_counts_only_by_the_programs_own_count
# EB4 the tests in the docs need the room of every program at once
ks '        Pick::Doc => one,' '        Pick::Doc if targets == 0 => one,' \
   a_group_grows_only_with_what_was_measured
# SG29 one small program first, and the next group is forty; SG30 a group never grows
ks '    let most = GROUP_MAX.min(last.saturating_mul(2)).max(1);' '    let most = GROUP_MAX.max(last);' \
   a_group_grows_only_with_what_was_measured
ks '    let most = GROUP_MAX.min(last.saturating_mul(2)).max(1);' '    let most = GROUP_MAX.min(last).max(1);' \
   a_group_grows_only_with_what_was_measured
# SG31 what ran is not remembered: always one; SG32 the next kind goes on from the last kind's size
ks '            self.last = pick.names();' '            self.last = pick.names().min(0);' \
   groups_of_a_kind_begin_with_one_and_double_at_most
ks '        self.last = 0;' '        self.last = self.last.max(self.last);' \
   groups_of_a_kind_begin_with_one_and_double_at_most
# SG26 a target switched off in its manifest is not said
ks '                off.push(at);' '                off.extend(Some(at).filter(|_| false));' every_target_is_counted_or_refused
# SG27 a doc test has another name on Windows; SG28 the prefix stays, no test program is known by its path;
# EB26 it goes from a network path too
ks "    text.replace('\\\\', \"/\")" '    text.to_owned()' a_doc_test_has_one_name_on_three_systems
ks '    path.strip_prefix(r"\\?\")' '    path.strip_prefix(r"\\??\")' a_windows_path_is_written_as_cargo_writes_it
ks '        .filter(|p| !p.starts_with(r"UNC\"))' '        .filter(|p| !p.is_empty())' a_windows_path_is_written_as_cargo_writes_it

# ── beside others, short of disk, asked to stop, a tool not there (review of 12-23) ──
# M1 --early starts beside another run; M1b a lease that ran out is passed over
ks '    if let Err(who) = (a.alone)(&before.facts) {' '    if let Some(who) = (a.alone)(&before.facts).err().filter(|_| !a.early) {' \
   beside_another_run_it_does_not_start_early_or_not
ke '        Lease::Ours | Lease::None if others == "none" => Ok(()),' \
   '        Lease::Ours | Lease::None | Lease::RanOut if others == "none" => Ok(()),' \
   only_a_lease_nobody_wrote_down_may_be_passed_over
# M2 below the floor cargo goes on to its end; M2b what it built at once stays on the full disk
ks '            room::after(least, self.a.floor, "").map(|_| Why::Disk)' \
   '            room::after(least, self.a.floor, "").map(|_| Why::Disk).filter(|_| false)' \
   short_of_disk_on_the_way_cargo_is_stopped_and_what_it_built_is_gone
ks '        if !whole || full.is_some() {' '        if !whole {' \
   short_of_disk_on_the_way_cargo_is_stopped_and_what_it_built_is_gone
# M3 asked to stop, cargo goes on to its end; M3b the stop ends the program and leaves cargo; M3c only the
# command itself is stopped, not what it started
ks '                return Some(Why::Asked);' '                let _ = Why::Asked;' \
   asked_to_stop_it_takes_its_cargo_along_and_settles_nothing
python3 -I scripts/knife.py xtask/src/suite_run.rs \
  '        stop::catch().map_err(|e| format!("a stop could not be listened for: {e}"))?;' '' \
  --expect-fail a_stop_ends_the_cargo_it_started_and_settles_nothing \
  -- cargo test -p aib-xtask --locked --test suite_stop
python3 -I scripts/knife.py crates/aib-sys/src/watched.rs '            stop_group(pid);' \
  '            let _ = (child.kill(), stop_group as fn(u32));' \
  --expect-fail a_watched_command_is_stopped_with_its_children_and_nothing_else_is \
  -- cargo test -p aib-sys --locked --lib watched::tests::a_watched_command_is_stopped_with_its_children_and_nothing_else_is
# M4 a tool that is not there is not said
ks '        why.push(format!("tools_missing({})", missing.join(",")));' '        let _ = &missing;' \
   a_tool_that_is_not_there_makes_it_no_evidence

# ── room and needs ──
# RM1 the budget adds room; RM2 not measured is enough; RM6 exactly the floor left is enough; EB2 one byte
# above it is too little
kr '        Some((budget, used)) => system.min(budget.saturating_sub(used)),' \
   '        Some((budget, used)) => system.max(budget.saturating_sub(used)),' \
   a_budget_only_makes_the_free_space_smaller
kr '        None => Err("disk:free-not-measured".into()),' '        None => Ok(()),' \
   work_starts_only_with_the_floor_and_its_growth_free
kr '        Some(a) if a <= floor.saturating_add(grows) => Err(format!(' \
   '        Some(a) if a < floor.saturating_add(grows) => Err(format!(' \
   work_starts_only_with_the_floor_and_its_growth_free
kr '        Some(a) if a <= floor.saturating_add(grows) => Err(format!(' \
   '        Some(a) if a <= floor.saturating_add(grows) + 1 => Err(format!(' \
   work_starts_only_with_the_floor_and_its_growth_free
# RM3 the words of a full disk are not looked for; RM4 a knife takes the whole root every time
kr '    if let Some(m) = full_mark(output) {' '    if let Some(m) = full_mark("").filter(|_| output.is_empty()) {' \
   what_ended_on_a_full_disk_did_not_run_green_or_red
kr '    own_last.or(round_max).unwrap_or(if whole_baseline {' \
   '    own_last.or(round_max).filter(|_| false).unwrap_or(if whole_baseline {' \
   a_knife_is_counted_by_how_much_more_it_takes
# RM5 a spent quota is not a full disk
kr '    MARKS.into_iter().find(|m| low.contains(m))' '    MARKS.into_iter().filter(|m| !m.contains("quota")).find(|m| low.contains(m))' \
   what_ended_on_a_full_disk_did_not_run_green_or_red
# ND1 a need that was not measured is there; ND2 a wildcard; ND3 a word not known
kn '            .find(|n| have.get(n.as_str()).copied().flatten() != Some(true))' \
   '            .find(|n| have.get(n.as_str()).copied().flatten() == Some(false))' \
   a_test_lacks_what_is_missing_or_not_measured
kn "        if test.contains(['*', '?']) {" "        if test.contains(['?']) {" one_wrong_row_refuses_the_list
kn '            if !WORDS.contains(&n) {' '            if !WORDS.contains(&n) && n.is_empty() {' one_wrong_row_refuses_the_list

# ── control: a comment only, everything stays green ──
cargo run -q --locked -p aib-xtask -- knife-control --name ES0 \
  --mark xtask/src/suite_run.rs '/// The most targets of one group.' \
  --named suite_run::tests::a_group_grows_only_with_what_was_measured \
  -- cargo test -p aib-xtask --locked --bin aib-xtask suite_run::tests::a_group_grows_only_with_what_was_measured
echo "KNIVES-OK env-suite 90"
