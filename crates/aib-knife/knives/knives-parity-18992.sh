#!/usr/bin/env bash
# aib-knives: os=unix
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
kp crates/aib-knife/src/runner.rs '                .and_then(|mut w| w.write_all(f.orig).and_then(|()| w.sync_all()))' \
  '                .and_then(|mut w| w.write_all(f.new).and_then(|()| w.sync_all()))' \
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
kp crates/aib-knife/src/read_sh.rs '        || miss_end(t)' '        || miss_end(t) || t.starts_with("if ")' \
  an_if_that_is_not_read_is_flagged
kp crates/aib-knife/src/read_sh.rs '            (Some(false), _) if !t.starts_with("if ") && !t.starts_with("case ") => continue,' '            (Some(false), _) => continue,' \
  an_if_that_is_not_read_is_flagged
kp crates/aib-knife/src/read_sh.rs '    for _ in 0..4 {' '    for _ in 0..1 {' \
  a_wrapper_may_call_a_wrapper
kp crates/aib-knife/src/runner.rs '        if total == 0 && self.left_here {' '        if total == 0 {' \
  a_file_that_leaves_before_its_first_knife_is_no_failure_and_no_bite
kp crates/aib-knife/src/runner.rs '    if left_here && knives.is_empty() && pre_not_run == 0 {' '    if left_here && knives.is_empty() {' \
  a_file_that_leaves_before_its_first_knife_is_no_failure_and_no_bite
# KP26 a tree that is not there is taken (and would be made by the note's folder)
kp crates/aib-knife/src/runner.rs '    if !root.is_dir() {' '    if !root.is_dir() && root.as_os_str().is_empty() {' \
  a_command_runs_in_the_callers_tree
# KP27-KP35 a file is put back only over what the knife left there (afb95 12-12 M1, L1); the whole note is read first
kp crates/aib-knife/src/runner.rs '    } else if f.new.starts_with(cur) || f.orig.starts_with(cur) {' \
  '    } else if true || f.new.starts_with(cur) || f.orig.starts_with(cur) {' \
  a_file_somebody_changed_since_is_not_written_over
kp crates/aib-knife/src/runner.rs '    } else if f.new.starts_with(cur) || f.orig.starts_with(cur) {' \
  '    } else if f.new == cur || f.orig.starts_with(cur) {' \
  a_file_somebody_changed_since_is_not_written_over
kp crates/aib-knife/src/runner.rs '    } else if f.new.starts_with(cur) || f.orig.starts_with(cur) {' \
  '    } else if f.new.starts_with(cur) {' \
  a_file_somebody_changed_since_is_not_written_over
kp crates/aib-knife/src/runner.rs '            let at = match fs::write(&kept, f.orig) {' \
  '            let at = match fs::write(&kept, f.new) {' \
  a_file_somebody_changed_since_is_not_written_over
kp crates/aib-knife/src/runner.rs '        if !changed.is_empty() {' \
  '        if changed.len() == files.len() {' \
  several_files_are_put_back_together
kp crates/aib-knife/src/runner.rs '            b.extend_from_slice(f.new);' \
  '            b.extend_from_slice(f.new); break;' \
  several_files_are_put_back_together
kp crates/aib-knife/src/runner.rs '                Now::Ours => ours.push((file.clone(), f)),' \
  '                Now::Ours => { let _ = fs::write(&file, f.orig); ours.push((file.clone(), f)) }' \
  a_note_is_read_whole_before_the_first_file_is_written
kp crates/aib-knife/src/runner.rs '                return Err(format!("in place: {} is named twice", f.rel));' \
  '                let _ = format!("in place: {} is named twice", f.rel);' \
  a_note_refuses_a_file_named_twice_and_a_path_of_two_lines
kp crates/aib-knife/src/runner.rs '        Place::Here(_, j) => match j.put_back() {' \
  '        Place::Here(_, j) => match Some(j).filter(|_| false).map_or(Ok(Vec::new()), Journal::put_back) {' \
  a_knife_not_written_is_undone_at_once
kp crates/aib-knife/src/runner.rs '            Place::Here(_, j) => (!j.put_back()?.is_empty(), true),' \
  '            Place::Here(_, j) => (!j.put_back().unwrap_or_default().is_empty(), true),' \
  a_file_changed_while_the_knife_runs_stops_the_run
# KP37 a page knife that could not run here is no bite (afb95 12-12 L5)
kp crates/aib-knife/src/runner.rs '    if !not_run_in(r.output.as_deref().unwrap_or("")).is_empty() {' \
  '    if not_run_in(r.output.as_deref().unwrap_or("")).len() > 1 {' \
  a_page_that_could_not_run_here_is_no_bite
# KP38-KP42 what this reader does not follow is flagged, not passed over (afb95 12-12 L2, L3)
kp crates/aib-knife/src/read_sh.rs '            (Some(_), _) if first_word(t, "elif") || first_word(t, "fi") => {' \
  '            (Some(_), _) if first_word(t, "elif") => {' \
  an_if_not_closed_plainly_is_flagged
kp crates/aib-knife/src/read_sh.rs '            (Some(_), _) if first_word(t, "elif") || first_word(t, "fi") => {' \
  '            (Some(_), _) if first_word(t, "fi") => {' \
  an_if_not_closed_plainly_is_flagged
kp crates/aib-knife/src/read_sh.rs '    if branch.is_some() {' \
  '    if branch.is_some() && !items.is_empty() {' \
  an_if_not_closed_plainly_is_flagged
kp crates/aib-knife/src/read_sh.rs '                .is_some_and(|said| !said.contains(['"'"'"'"'"', '"'"'`'"'"', '"'"'\\'"'"']) && !said.contains("$("))' \
  '                .is_some_and(|said| !said.contains("$("))' \
  a_line_passed_over_holds_one_command
kp crates/aib-knife/src/read_sh.rs '            (None, '"'"';'"'"' | '"'"'&'"'"' | '"'"'|'"'"') => return false,' \
  '            (None, '"'"';'"'"' | '"'"'|'"'"') => return false,' \
  a_line_passed_over_holds_one_command
# KP43-KP46 the file's control: read by its words, green only by its own words and its exit, run with the tree free
kp crates/aib-knife/src/read_sh.rs '        } else if words.len() > CONTROL.len() && words.iter().zip(CONTROL).all(|(w, c)| w == c) {' \
  '        } else if words.len() > CONTROL.len() && words.iter().zip(CONTROL).take(7).all(|(w, c)| w == c) {' \
  a_control_is_read_with_its_words_and_nothing_like_it_is
kp crates/aib-knife/src/runner.rs '        Some(0) if green => Some(true),' \
  '        Some(0) if green || true => Some(true),' \
  a_control_is_green_only_by_its_own_words_and_its_exit
kp crates/aib-knife/src/runner.rs '        if self.control_red > 0 {' \
  '        if self.control_red > 1 {' \
  a_control_not_green_is_never_a_pass
kp crates/aib-knife/src/runner.rs '        Source::InPlace => None,' \
  '        Source::InPlace => Some(Place::open(repo, src)?),' \
  a_control_runs_with_the_tree_free
# KP47-KP50 a page's test is started and read as page_static.rs does it (aeb5c 12-12 M2, L3)
kp crates/aib-knife/src/runner.rs '    "--no-concurrent-sparkplug",' \
  '    "--no-warnings",' \
  page_knives_route_to_node_directly
kp crates/aib-knife/src/runner.rs '        Noop::Green if page && !said(PAGE_PASSED) => Noop::Red,' \
  '        Noop::Green if page && !said(PAGE_PASSED) && k.old.is_empty() => Noop::Red,' \
  a_page_passes_only_when_it_says_so
kp crates/aib-knife/src/runner.rs '    if r.rc == Some(0) && said(PAGE_PASSED) {' \
  '    if r.rc == Some(0) {' \
  a_page_passes_only_when_it_says_so
kp crates/aib-knife/src/runner.rs '            timed_out: r.timed_out || said(PAGE_TIMEOUT),' \
  '            timed_out: r.timed_out,' \
  a_page_that_could_not_run_here_is_no_bite
# KP51 another umask is passed over (aeb5c 12-12 L4)
kp crates/aib-knife/src/read_sh.rs '        || t.split('"'"'#'"'"').next().is_some_and(|c| c.trim_end() == UMASK)' \
  '        || t.split('"'"'#'"'"').next().is_some_and(|c| c.trim_end() == UMASK || c.starts_with("umask "))' \
  another_umask_and_an_export_are_flagged
# KP52-KP54 --verify-parse on Windows: Git's bash, never WSL's two (aeb5c 12-13 knife-count r2 M1)
kp crates/aib-knife/src/parity.rs '    for d in dirs.iter().filter(|d| d.is_absolute() && !wsl(d)) {' \
  '    for d in dirs.iter().filter(|d| d.is_absolute() && (!wsl(d) || true)) {' \
  the_bash_is_gits_and_not_wsls
kp crates/aib-knife/src/parity.rs '        d == system || d.starts_with(&format!("{system}/")) || d.ends_with("/windowsapps")' \
  '        d == system || d.starts_with(&format!("{system}/")) || d.ends_with("/windowsapps/")' \
  the_bash_is_gits_and_not_wsls
kp crates/aib-knife/src/parity.rs '            let beside = d.ancestors().skip(1).take(2);' \
  '            let beside = d.ancestors().skip(1).take(1);' \
  the_bash_is_gits_and_not_wsls
# KP55-KP57 a `case` on the system: the arm bash runs is read, another arm or pattern is flagged (knives-agypin-001c4.sh)
kp crates/aib-knife/src/read_sh.rs '    known.then(|| names.contains(&os))' \
  '    known.then(|| names.contains(&os) || true)' \
  a_case_on_the_system_reads_its_arm_where_bash_runs_it
kp crates/aib-knife/src/read_sh.rs '    let known = names.iter().all(|n| ["Darwin", "Linux"].contains(n));' \
  '    let known = names.iter().all(|n| ["Darwin", "Linux"].contains(n) || !n.is_empty());' \
  a_case_on_the_system_reads_its_arm_where_bash_runs_it
kp crates/aib-knife/src/read_sh.rs '            (Some(_), _) if in_case && t.contains(";;") => {' \
  '            (Some(_), _) if in_case && t.contains(";;;") => {' \
  a_case_on_the_system_reads_its_arm_where_bash_runs_it
# KP58-KP65 exit 0 is no green start: the test a knife names is seen passing, each its own
kp crates/aib-knife/src/runner.rs '    match decide_noop(r, named) {' \
  '    match decide_noop(r, named.filter(|_| k.old.is_empty())) {' \
  a_start_is_green_only_when_the_named_test_is_seen_passing
kp crates/aib-knife/src/runner.rs '    let named = (!page).then_some(std::slice::from_ref(&k.expect_fail));' \
  '    let named = (!page || true).then_some(std::slice::from_ref(&k.expect_fail));' \
  a_page_passes_only_when_it_says_so
kp crates/aib-knife/src/outcome.rs '        if !missing.is_empty() {' \
  '        if !missing.is_empty() && passed.is_empty() {' \
  a_start_is_green_only_when_the_named_test_is_seen_passing
kp crates/aib-knife/src/outcome.rs '        if !missing.is_empty() {' \
  '        if !missing.is_empty() && !passed.is_empty() {' \
  a_start_is_green_only_when_the_named_test_is_seen_passing
kp crates/aib-knife/src/outcome.rs '    if !failed_names(r.output.as_deref().unwrap_or("")).is_empty() {' \
  '    if failed_names(r.output.as_deref().unwrap_or("")).len() > 9 {' \
  a_noop_that_says_failed_and_exits_0_is_red
kp crates/aib-knife/src/runner.rs '            if noop != Noop::Green {' \
  '            if noop != Noop::Green && base.is_none() {' \
  each_knife_of_a_command_is_asked_for_its_own_test
kp crates/aib-knife/src/runner.rs '            if matches!(noop, Noop::Green | Noop::NotSeenPassing(_)) {' \
  '            if matches!(noop, Noop::Green) {' \
  each_knife_of_a_command_is_asked_for_its_own_test
kp crates/aib-knife/src/runner.rs '        Noop::NotSeenPassing(_) if several_passed(k, r) => Noop::Green,' \
  '        Noop::NotSeenPassing(_) if several_passed(k, r) && page => Noop::Green,' \
  a_start_is_green_only_when_the_named_test_is_seen_passing
