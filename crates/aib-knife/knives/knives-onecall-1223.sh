#!/usr/bin/env bash
# aib-knives: os=unix
# One knife from the command line (`aib-knife scripts/knife.py FILE OLD NEW ...`, crates/aib-knife/src/onecall.rs):
# what makes it say and exit as the Python script did, the file put back, and the readers that take its spelling
# for a knife. Each one taken out must turn its own test red. Run from the repo root.
set -eu
umask 022
ku() { python3 -I scripts/knife.py crates/aib-knife/src/onecall.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib onecall::; }
kc() { python3 -I scripts/knife.py crates/aib-knife/src/onecall.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --test onecall; }
# KOC0 control: a comment changes, every test of the call stays green
cargo run -q --locked -p aib-xtask -- knife-control --name KOC0 \
  --mark crates/aib-knife/src/onecall.rs '/// How a knife that was put in ended: what to say on stdout, and the exit.' \
  --run 'test onecall::tests::onecall_=6' --run 'test onecall_=9' \
  -- cargo test -p aib-knife --locked onecall
# KOC1 a command that failed is a bite whatever it says; KOC2 a named test is one though the command passed
kc '    let (verdict, exit) = if rc != 0 && hit {' '    let (verdict, exit) = if rc != 0 || hit {' \
  onecall_a_knife_says_and_exits_as_knife_py
kc '    let (verdict, exit) = if rc != 0 && hit {' '    let (verdict, exit) = if hit {' \
  onecall_a_build_knife_says_and_exits_as_knife_build_py
# KOC3 a knife that missed exits 0
kc '        ("MISSES", 1)' '        ("MISSES", 0)' onecall_a_knife_says_and_exits_as_knife_py
# KOC4 another test's red counts
kc '            let hit = failed.iter().any(|t| t.contains(&c.expect));' \
  '            let hit = !failed.is_empty();' onecall_a_knife_says_and_exits_as_knife_py
# KOC5 a message that only holds the expected one counts
kc '            let hit = panics.contains(&c.expect);' \
  '            let hit = panics.iter().any(|p| p.contains(&c.expect));' \
  onecall_a_build_knife_says_and_exits_as_knife_build_py
# KOC6 OLD there twice goes in at the first
ku '    let Some(at) = read.find(old).filter(|_| n == 1) else {' \
  '    let Some(at) = read.find(old).filter(|_| n >= 1) else {' \
  onecall_the_old_text_is_found_over_both_line_ends_and_the_rest_stays
# KOC7 an anchor that is not there once exits as a miss
kc '            return Ok((say, 2));' '            return Ok((say, 1));' onecall_a_knife_says_and_exits_as_knife_py
# KOC8 a file with CR LF is not read as LF; KOC9 NEW goes in with LF
ku '    text.replace("\r\n", "\n").replace('"'\r', \"\n\")" '    text.replace('"'\r', \"\n\")" \
  onecall_the_old_text_is_found_over_both_line_ends_and_the_rest_stays
kc '        lf(new).replace('"'\n', \"\r\n\")" '        lf(new)' \
  onecall_a_crlf_file_takes_an_lf_knife_and_is_put_back_byte_for_byte
# KOC10 the file stays knifed
kc '    journal.put_back().map_err(held)?;' '    let _ = &journal;' onecall_a_knife_says_and_exits_as_knife_py
# KOC11 it is not noted before it is changed: after a stop nobody knows what it was
python3 -I scripts/knife.py crates/aib-knife/src/onecall.rs '    journal.note_all(&[noted]).map_err(held)?;' \
  '    let _ = (&journal, noted);' \
  --expect-fail a_stop_puts_the_file_back_and_ends_the_tree -- cargo test -p aib-knife --locked --test stop
# KOC12 a stop is not heard once the file is back: a verdict is given
python3 -I scripts/knife.py crates/aib-knife/src/onecall.rs $'    journal.put_back().map_err(held)?;\n    go_on().map_err(held)?;' \
  $'    journal.put_back().map_err(held)?;' \
  --expect-fail a_stop_puts_the_file_back_and_ends_the_tree -- cargo test -p aib-knife --locked --test stop
# KOC13 the tree is not looked at before the file is read: what a killed run left is taken for the file
kc '    let (journal, back) = Journal::open(&root).map_err(held)?;' \
  '    let (journal, back) = Journal::open(&root.join("target")).map_err(held)?;' \
  onecall_what_a_killed_run_left_is_put_back_first
# KOC14 a file outside the caller's folder is looked for in it
kc '            let root = git.unwrap_or(up);' '            let root = git.map_or(here, |_| up);' \
  onecall_a_file_outside_the_callers_folder_is_cut_and_put_back
# KOC15 a signal is not said
kc '        None => -i64::from(signal.unwrap_or(1)),' '        None => -i64::from(signal.map_or(1, |_| 1)),' \
  onecall_a_command_ended_by_a_signal_is_said_as_python_says_it
# KOC16 any line with FAILED at its end names a test
ku '.filter(|l| l.starts_with("test ") && l' '.filter(|l| l' onecall_only_a_libtest_line_names_a_failed_test
# KOC17 any error of rustc gives a message; KOC18 the colour stays in
ku '            inside = line.starts_with("error[E0080]");' '            inside = line.starts_with("error");' \
  onecall_only_a_const_evaluation_error_gives_a_message
ku '    let out = plain(&lf(out));' '    let out = plain("") + &lf(out);' \
  onecall_only_a_const_evaluation_error_gives_a_message
# KOC19 a word too many is passed over; KOC20 an OLD with a blank after its dash is no text
ku '    if !more.is_empty() {' '    if more.len() > 9 {' onecall_words_are_read_as_argparse_reads_them
ku "    if number || w.contains(' ') {" '    if number {' onecall_words_are_read_as_argparse_reads_them
# KOC21 any program's argument that ends in the name is taken for the script
ku '        let is = |name: &str| w == name || w.ends_with(&format!("/{name}"));' \
  '        let is = |name: &str| w.ends_with(name);' onecall_only_the_two_scripts_are_taken
# KOC22 a name is printed as Rust prints it
ku "    let quote = if s.contains('\\'') && !s.contains('\"') {" "    let quote = if !s.contains('\"') {" \
  onecall_a_name_is_printed_as_python_prints_it
# The readers that go by the program's name. KOC23 the hook lets the Rust spelling by
python3 -I scripts/knife.py crates/aib-seathook/src/knifeguard.rs \
  ' || matches!(b, "aib-knife" | "aib-knife.exe") {' ' {' \
  --expect-fail knife_runs_outside_the_fleet_are_refused -- cargo test -p aib-seathook --locked --lib knifeguard::
# KOC24 a step written with it is no knife step
python3 -I scripts/knife.py crates/aib-slice/src/gatecontent.rs \
  '        .strip_prefix("aib-knife scripts/knife.py ")' '        .strip_prefix("no-knife scripts/knife.py ")' \
  --expect-fail one_step_for_the_own_crate_is_a_non_gate -- cargo test -p aib-slice --locked --lib gatecontent::
# KOC25 a line of it with more after it is not read
python3 -I scripts/knife.py xtask/src/knife_here.rs '["python3", "aib-knife"];' '["python3", "python"];' \
  --expect-fail a_line_that_starts_with_either_knife_program_is_run -- cargo test -p aib-xtask --locked knife_here::
# KOC26 the parity check has no stand-in for it: the real one would be run
python3 -I scripts/knife.py crates/aib-knife/src/parity.rs '["python3", "aib-knife", "cargo"]' '["python3", "cargo"]' \
  --expect-fail a_control_is_compared_and_not_run -- cargo test -p aib-knife --locked --lib parity::
# On GitHub (xtask/tests/knife_tools.rs). KOC27 a job starts it and has not put it on PATH; KOC28 a script a
# workflow runs calls Python again; KOC29 the step puts nothing on PATH; KOC30 a program that does not work is left
kg() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-xtask --locked --test knife_tools; }
kg .github/workflows/ci.yml '        run: bash xtask/ci/knife-tools.sh' '        run: bash xtask/ci/no-tools.sh' \
  a_job_that_starts_aib_knife_has_it_on_path_before
kg scripts/knives-signlint.sh 'k() { aib-knife scripts/knife.py' 'k() { python3 -I scripts/knife.py' \
  nothing_a_workflow_runs_knives_with_is_python
kg xtask/ci/knife-tools.sh '>> "${GITHUB_PATH:?no GITHUB_PATH}"' '>> "${GITHUB_PATH:?no GITHUB_PATH}.no"' \
  the_tools_step_leaves_a_program_that_works_or_stops_the_job
kg xtask/ci/knife-tools.sh '"$dir/aib-knife$exe" scripts/knife-build.py --self-test' ': # knife: not tried' \
  the_tools_step_leaves_a_program_that_works_or_stops_the_job
# KOC31 a command that was red and then hung counts as a bite
kc '    if run.timed_out {' '    if run.timed_out && rel.is_empty() {' onecall_a_command_over_its_limit_does_not_bite
