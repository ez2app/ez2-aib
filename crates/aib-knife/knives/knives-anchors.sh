#!/usr/bin/env bash
# aib-knives: os=unix
# The "knife anchors knives (macOS)" step of aibd.yml's rust job, moved here word for word
# (519d0 11-16 23:5x: aibd.yml was 448,728 B of the 450,000 its line 44 allows; new knives go in
# crates/<c>/knives/, the workflow keeps the call). These knives break aib-xtask knife-anchors
# (xtask/src/knife_anchors.rs); they sit with aib-knife, the knife crate, because xtask/ is not a
# Rust CI path and crates/** is. Run from the repo root; -eo pipefail is what GitHub's
# `shell: bash` gave the step when it was inline.
#
# the checker itself: a moved anchor must stay red, and a knife line it
# cannot read must never be skipped. Each knife must hit its own test.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
set -eu
ka() { python3 -I scripts/knife.py xtask/src/knife_anchors.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-xtask --locked; }
ka '    text.matches(old).count()' '    let _ = (text, old); 1 // knife: always once' \
  run_is_red_when_an_anchor_moved_and_green_when_it_is_there
ka '                    Err(e) => scan.unresolved.push(format!("{at}: {e}")),' \
  '                    Err(_) => {} // knife: skip what cannot be read' \
  what_cannot_be_read_is_unresolved_not_skipped
# KA3 (1ced7 #590 L3) a line that mentions knife.py in a form not read is skipped
ka '        if mentions && !handled {' '        if mentions && !handled && false { // knife' \
  what_cannot_be_read_is_unresolved_not_skipped
# KA4 (1ced7 #590 L3) no knife found reads as clean
ka '    if !unresolved.is_empty() || knives.is_empty() {' \
  '    if !unresolved.is_empty() || (knives.is_empty() && false) { // knife' \
  run_is_red_when_an_anchor_moved_and_green_when_it_is_there
# KA5 (1ced7 #590 H1) $'...' escapes not decoded (this line is itself $'...')
ka $'                    \'n\' => \'\\n\',' $'                    \'n\' => \'n\', // knife' \
  ansi_c_quoted_anchors_are_read_like_bash
# KA6 (a63ab #590 / #623 ck) a positional inside a word is not filled in
ka '                s.push_str(&t);' '                let _ = &t; // knife: argument dropped' \
  a_positional_inside_a_word_is_filled_in
# KA7 (519d0 11-15 08:11) the knife scripts under crates/*/knives/ are not read
ka '            files_in(&c.join("knives"), "sh", &mut files);' \
  '            let _ = &c; // knife' \
  a_crates_own_knife_script_is_read
# KA8 (ebb36 S66-shared 1) a loop over crates/<c>/knives/*.sh owns none of its scripts
ka '                    Some(dir) if dir.ends_with("/knives/") => scripts' \
  '                    Some(dir) if dir.ends_with("/knives/") && false => scripts // knife' \
  a_script_belongs_to_the_step_that_runs_it
# KA9 a script's knives keep an empty step (the ledger cannot key them by step)
ka '            k.step.clone_from(step);' \
  '            let _ = step; // knife' \
  the_repo_knives_each_have_a_step
# KA10 a script a second step also runs is not reported
ka '                        Some((j, st)) if *j == job && *st == step => {}' \
  '                        Some((j, st)) if *j == job || *st != step => {} // knife' \
  a_script_belongs_to_the_step_that_runs_it
# KA11 a comment line naming a script makes that step its owner
ka '            if step.is_empty() || line.trim_start().starts_with('\''#'\'') {' \
  '            if step.is_empty() { // knife' \
  a_script_belongs_to_the_step_that_runs_it
# KA12 (1ced7 kspec M1) a script a second step also runs is found and then dropped
ka '    unresolved.extend(twice);' '    let _ = twice; // knife' \
  a_script_two_steps_run_is_unresolved
# KA13 (7ebca 11-19) a knife whose test is not in the binary it runs passes
ka '    } else if bad > 0 || missing > 0 {' '    } else if bad > 0 { // knife' \
  run_is_red_when_a_knifes_test_is_not_in_the_binary_it_runs
# E3: run-knives.sh steps with AIB_KNIVES_ONLY_OS own only the scripts of those header oses
# KA14 the list is read and not used: the Linux and macOS cells both own every rust script (all "run twice")
ka '                                    l.iter().any(|o| o == os)' '                                    { let _ = (l, os); true } // knife' \
  a_run_knives_step_with_only_os_owns_only_the_scripts_of_those_oses
# KA15 the step's env line is not read (only the command-line form would work)
ka '                step_only = Some(only_list(v));' '                let _ = only_list(v); // knife' \
  a_run_knives_step_with_only_os_owns_only_the_scripts_of_those_oses
# KA16 a header with no os reads as unix, not run-knives.sh's macos
ka '    let mut os = "macos".to_string();' '    let mut os = "unix".to_string(); // knife' \
  a_run_knives_step_with_only_os_owns_only_the_scripts_of_those_oses
# KA17 a step's list is kept into the next step (the next job's run-knives takes the wrong scripts)
ka '                step_only = None;' '                // knife: kept' \
  a_run_knives_step_with_only_os_owns_only_the_scripts_of_those_oses
# KA18-KA23 (001c4 12-16, 9ad07 literal-only rule): a knife script's multi-line '...' / "..."
# anchor is read over its lines as bash reads it, and a $ bash leaves alone ($/ in a regex) is
# plain text; a workflow's run block, a line joined at a backslash and what bash expands stay
# unresolved
# KA18 a quote left open is never read on over the next lines (17 such knives unresolved)
ka '    let script = !(name.ends_with(".yml") || name.ends_with(".yaml"));' \
  '    let script = !(name.ends_with(".yml") || name.ends_with(".yaml")) && false; // knife' \
  a_quote_left_open_in_a_knife_script_goes_on_to_the_next_lines_as_bash_reads_it
# KA19 a workflow's run block is read on too (its YAML indent taken as the anchor's)
ka '    let script = !(name.ends_with(".yml") || name.ends_with(".yaml"));' \
  '    let script = !(name.ends_with(".yml") || name.ends_with(".yaml")) || true; // knife' \
  a_quote_left_open_in_a_knife_script_goes_on_to_the_next_lines_as_bash_reads_it
# KA20 a line taken that ends in a backslash is joined anyway
ka $'        if acc.ends_with(\'\\\\\') {' $'        if acc.ends_with(\'\\\\\') && false { // knife' \
  a_quote_left_open_in_a_knife_script_goes_on_to_the_next_lines_as_bash_reads_it
# KA21 the open line itself joined at a backslash: its next line read twice
ka '    if phys.get(n - 1) != Some(&first.as_str()) {' \
  '    if phys.get(n - 1) != Some(&first.as_str()) && false { // knife' \
  a_quote_left_open_in_a_knife_script_goes_on_to_the_next_lines_as_bash_reads_it
# KA22 a $ bash leaves alone is still unresolved
ka '        Some(c) if PLAIN_AFTER_DOLLAR.contains(c) || c.is_whitespace() => Ok(None),' \
  '        Some(c) if (PLAIN_AFTER_DOLLAR.contains(c) || c.is_whitespace()) && false => Ok(None),' \
  a_dollar_bash_leaves_as_it_is_is_plain_text
# KA23 every $ bash does not read as a name is plain ($( and $@ taken as text)
ka '        Some(c) => Err(format!("unsupported ${c}")),' '        Some(_) => Ok(None), // knife' \
  a_dollar_bash_leaves_as_it_is_is_plain_text
kt() { python3 -I scripts/knife.py xtask/src/knife_testname.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-xtask --locked; }
# KT1 a --test binary is read as the whole package
kt '        return after("--test").map(|n| (pkg, Target::Test(n)));' \
   '        return Some((pkg, Target::All)); // knife' \
  a_knife_for_a_unit_test_run_against_an_integration_binary_is_found
# KT2 the files a test binary pulls in by #[path] are not read
kt '            for rel in path_attrs(&text) {' \
   '            for rel in path_attrs(&text).into_iter().take(0) {' \
  a_knife_for_a_unit_test_run_against_an_integration_binary_is_found
# KT3 the module path of the expected name is matched whole
kt '    names.contains(expect.rsplit("::").next().unwrap_or(expect))' \
   '    names.contains(expect)' \
  function_names_and_the_last_part_of_the_expected_name
# KT4 a word ending in fn starts a name
kt '        if at > 0 && ident(b[at - 1]) {' \
   '        if false && at > 0 && ident(b[at - 1]) {' \
  function_names_and_the_last_part_of_the_expected_name
# KT5 a part of a test's name is taken (aib-knife counts whole names only; aeb5c 12-12 M1)
kt '    names.contains(expect.rsplit("::").next().unwrap_or(expect))' \
   '    names.iter().any(|n| n.contains(expect.rsplit("::").next().unwrap_or(expect)))' \
  function_names_and_the_last_part_of_the_expected_name
