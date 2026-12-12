#!/usr/bin/env bash
# aib-xtask knife-control knives DKC1-DKC20 (9ad07 12-12; 18992 and aeb5c r1-r3): a knife file's control is one xtask
# command, no inline Python (R1): it changes a comment only, puts each file back byte for byte and gives no verdict
# when a command did not finish; knife-anchors reads its marks.
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh).
# Run from the repo root. Each knife must turn its own test red.
#
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kc() { python3 -I scripts/knife.py xtask/src/knife_control.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "knife_control::tests::$3"; }
ka() { python3 -I scripts/knife.py xtask/src/knife_anchors.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "knife_anchors::tests::$3"; }
ks() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_stop_puts_the_file_back_and_says_no_verdict \
       -- cargo test -p aib-xtask --locked --test control_stop; }
# DKC1 the files are not put back
kc '    let back = j.put_back().map(drop);' \
   '    let back = Ok(());' \
   each_run_prints_its_own_line
# DKC2 a file not put back is not said
kc '    let back = j.put_back().map(drop);' \
   '    let back = j.put_back().map(drop).or(Ok(()));' \
   a_file_not_put_back_keeps_the_note
# DKC3 the files are changed with no note kept first: a killed run leaves them changed
kc '    j.note_all(&noted)?;' '    let _ = noted;' \
   each_run_prints_its_own_line
# DKC17 a stop is not listened for: the program ends with the files changed
ks xtask/src/knife_control.rs '    if let Err(e) = aib_knife::stop::catch() {' \
   '    if let Err(e) = Ok::<(), std::io::Error>(()) {'
# DKC18 what a command said before it was ended is judged, and the next command starts
ks xtask/src/knife_control.rs '    if aib_knife::stop::asked() {' \
   '    if aib_knife::stop::asked() && std::path::Path::new("no-such-9ad07").exists() {'
# DKC19 the command that was running is not ended
ks crates/aib-sys/src/run_group.rs '            stop_group(pid);' \
   '            let _ = stop_group;'
# DKC4 a mark in code is taken
kc '        if e.comment && !in_comment(&e.file, &c.new, &e.old) {' \
   '        if e.comment && e.old.is_empty() && !in_comment(&e.file, &c.new, &e.old) {' \
   a_mark_not_once_or_in_no_comment_changes_nothing
# DKC5 a line that only starts like a test counts as passed
kc "        .filter(|l| l.starts_with(prefix) && l.trim_end().ends_with(\"ok\"))" \
   "        .filter(|l| l.starts_with(prefix) || l.trim_end().ends_with(\"=ok\"))" \
   each_run_prints_its_own_line
# DKC6 a red exit is GREEN when enough lines passed
kc '                    let ok = *rc == 0 && n >= w.least;' \
   '                    let ok = *rc >= 0 && n >= w.least;' \
   too_few_or_a_red_exit_is_red
# DKC7 a sum does not look at the exits
kc '        let ok = rcs.iter().all(|rc| *rc == 0) && total >= least;' \
   '        let ok = rcs.iter().any(|rc| *rc == 0) && total >= least;' \
   a_sum_is_one_line_and_every_command_exits_green
# DKC8 a name is there when another test starts with it
kc '                    out.lines().any(|l| l.trim_end() == want)' \
   '                    out.lines().any(|l| l.starts_with(want.trim_end_matches(" ... ok")))' \
   every_name_is_there_by_itself
# DKC9 only the first command runs
kc '    for s in &c.segments {' '    for s in c.segments.iter().take(1) {' \
   every_command_sees_every_change
# DKC10 a command past its time is RED, not without a verdict
kc '        return Err(format!("`{cmd}` ran past {timeout_s} s"));' \
   '        return Ok((1, format!("`{cmd}` ran past {timeout_s} s")));' \
   a_command_that_does_not_finish_gives_no_verdict
# DKC11 --run PREFIX=0 is taken: it is green on nothing
kc '        Ok(n) if n > 0 => Ok(n),' '        Ok(n) => Ok(n),' \
   a_bad_call_is_refused
# DKC12 --mark and --insert-before go together
kc '    if inserts && edits.iter().any(|e| e.comment) {' \
   '    if inserts && edits.iter().all(|e| e.comment) {' \
   a_bad_call_is_refused
# DKC20 (001c4, afb95 12-13) a call that ends in --then is taken: one command fewer runs than was meant
kc '    if then {' '    if then && raws.is_empty() {' \
   a_bad_call_is_refused
# DKC13 the word after `control` is not said
kc '                    said.say(&c.name, w.tail.as_deref(), ok, &rest);' \
   '                    said.say(&c.name, w.tail.as_deref().filter(|t| t.is_empty()), ok, &rest);' \
   each_run_prints_its_own_line
# DKC14 knife-anchors does not read --insert-before
ka '                } else if is(w, "--mark") || is(w, "--insert-before") {' \
   '                } else if is(w, "--mark") {' \
   a_controls_marks_are_read
# DKC15 a control's mark there twice is fine
ka '            Ok((1, false)) => println!("ok    {}  {}  control {shown:?}", m.at, m.file),' \
   '            Ok((1.., false)) => println!("ok    {}  {}  control {shown:?}", m.at, m.file),' \
   run_is_red_when_a_controls_mark_is_not_there_once
# DKC16 a control's mark in a line of code is fine
ka '            let code = m.comment && !crate::knife_control' \
   '            let code = m.text.is_empty() && !crate::knife_control' \
   run_is_red_when_a_controls_mark_is_not_there_once
