#!/usr/bin/env bash
# aib-knife's verdicts match knife.py where knife.py moved first (TODO-knife-xtask r2 items 2, 6 and 7; 18992 12-12):
# a test that could not run here (no node) is never a bite, never survived and never a green noop (KP1, KP2, KP5),
# every bite prints where it went red and why (KP3, KP4),
# the root cd line is passed over and only it (KP6, KP7), $1-$9 and quotes are read as bash reads them (KP8-KP10, KP13),
# and --in-place puts back what a killed run left, one run at a time (KP11, KP12). Pure code and files: every OS.
# Run from the repo root.
set -eu
kp() { python3 -I scripts/knife.py "$1" "$2" "$3" \
         --expect-fail "$4" -- cargo test -p aib-knife --locked --lib; }
kp crates/aib-knife/src/outcome.rs '    if !not_run_in(out).is_empty() {' '    if not_run_in(out).len() > 1 {' \
  a_test_that_could_not_run_is_never_a_bite_nor_survived
kp crates/aib-knife/src/outcome.rs '    if !not_run_in(r.output.as_deref().unwrap_or("")).is_empty() {' '    if not_run_in(r.output.as_deref().unwrap_or("")).len() > 1 {' \
  a_noop_that_could_not_run_is_not_green
kp crates/aib-knife/src/names.rs '        .map(|(i, l)| (cut(l), ls.get(i + 1).map(|n| cut(n))))' '        .map(|(i, l)| (cut(l), ls.get(i + 2).map(|n| cut(n))))' \
  each_panic_is_read_with_its_reason
kp crates/aib-knife/src/names.rs '    let cut = |s: &str| s.trim().chars().take(300).collect::<String>();' '    let cut = |s: &str| s.trim().chars().take(301).collect::<String>();' \
  each_panic_is_read_with_its_reason
kp crates/aib-knife/src/outcome.rs "        .map(|w| w.trim_end_matches([' ', '(']))" "        .map(|w| w.trim_end_matches(['(']))" \
  a_test_that_could_not_run_is_never_a_bite_nor_survived
kp crates/aib-knife/src/read_sh.rs '        || ROOT_CD.contains(&t)' '        || ROOT_CD[..1].contains(&t)' \
  the_line_to_the_repo_root_is_passed_over_and_other_cds_are_not
kp crates/aib-knife/src/read_sh.rs '        || ROOT_CD.contains(&t)' '        || ROOT_CD.contains(&t) || t.starts_with("cd ")' \
  the_line_to_the_repo_root_is_passed_over_and_other_cds_are_not
kp crates/aib-knife/src/read_sh.rs "                        cur.push('\\\\');" "                        let _ = '\\\\';" \
  double_quotes_keep_a_backslash_bash_keeps
kp crates/aib-knife/src/read_sh.rs '                    for v in positional(&mut chars, args)?.chars() {' \
  '                    for v in positional(&mut chars, args)?.split_whitespace().collect::<String>().chars() {' \
  a_wrapper_takes_its_arguments_as_bash_does
kp crates/aib-knife/src/read_sh.rs '        return Err("a $ outside a wrapper function".into());' '        return Ok(String::new());' \
  a_dollar_or_a_backtick_that_is_not_read_is_flagged
kp crates/aib-knife/src/runner.rs '    Ok((line, &b[cut + 1..]))' \
  '    Ok((line, &b[cut..]))' \
  a_killed_in_place_run_is_put_back_by_the_next
kp crates/aib-knife/src/runner.rs '        match lock.try_lock() {' '        match lock.try_lock_shared() {' \
  a_killed_in_place_run_is_put_back_by_the_next
kp crates/aib-knife/src/read_sh.rs '                _ => return Err("an escape in $'"'"'...'"'"' that is not read".into()),' \
  '                c => out.extend(c), // knife: an escape not known is guessed' \
  ansi_c_quotes_are_read_as_bash_reads_them
# KP14-KP20 what bash does not run here is not read as a knife, and an `if` that is not read is flagged
kp crates/aib-knife/src/read_sh.rs '                if holds {' '                if holds && false {' \
  a_file_that_leaves_on_this_system_is_read_up_to_there
kp crates/aib-knife/src/read_sh.rs '                branch = Some(!runs);' '                branch = Some(runs);' \
  an_if_on_the_system_reads_the_branch_bash_runs
kp crates/aib-knife/src/read_sh.rs '        || MISS_ENDS.iter().any(|m| t.starts_with(m))' '        || MISS_ENDS.iter().any(|m| t.starts_with(m)) || t.starts_with("if ")' \
  an_if_that_is_not_read_is_flagged
kp crates/aib-knife/src/read_sh.rs '            (Some(false), _) if !t.starts_with("if ") => continue,' '            (Some(false), _) => continue,' \
  an_if_that_is_not_read_is_flagged
kp crates/aib-knife/src/read_sh.rs '    for _ in 0..4 {' '    for _ in 0..1 {' \
  a_wrapper_may_call_a_wrapper
kp crates/aib-knife/src/runner.rs '        if total == 0 && self.left_here {' '        if total == 0 {' \
  a_file_that_leaves_before_its_first_knife_is_no_failure_and_no_bite
kp crates/aib-knife/src/runner.rs '    if left_here && knives.is_empty() && pre_not_run == 0 {' '    if left_here && knives.is_empty() {' \
  a_file_that_leaves_before_its_first_knife_is_no_failure_and_no_bite
# KP21-KP25 a note of several files (knife-control, 9ad07 12-12): one left out, or put back before the
# whole note was read, or a file noted twice, would leave or write changed text
kp crates/aib-knife/src/runner.rs '        for (rel, orig) in files {' '        for (rel, orig) in &files[..1] {' \
  several_files_are_put_back_together
kp crates/aib-knife/src/runner.rs '            to.push((file, *orig));' \
  '            fs::write(&file, orig).map_err(|e| e.to_string())?; to.push((file, *orig));' \
  a_note_is_read_whole_before_the_first_file_is_written
kp crates/aib-knife/src/runner.rs '        if after.len() < len {' '        let len = len.min(after.len()); if after.len() < len {' \
  a_note_is_read_whole_before_the_first_file_is_written
kp crates/aib-knife/src/runner.rs '            if seen.contains(&file) {' '            if seen.contains(&file) && files.is_empty() {' \
  a_note_refuses_a_file_named_twice_and_a_path_of_two_lines
kp crates/aib-knife/src/runner.rs "            if rel.contains('\\n') {" "            if rel.contains('\\n') && files.is_empty() {" \
  a_note_refuses_a_file_named_twice_and_a_path_of_two_lines
# KP26 a tree that is not there is taken (and would be made by the note's folder)
kp crates/aib-knife/src/runner.rs '    if !root.is_dir() {' '    if !root.is_dir() && root.as_os_str().is_empty() {' \
  a_command_runs_in_the_callers_tree
