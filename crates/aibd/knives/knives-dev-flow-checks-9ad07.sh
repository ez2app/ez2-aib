#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.1.5 §2, §3 (做法 r2; afb95 r2 L1-L3, on 36c1f4131 L1 N4): what AIB checks by itself
# when a ticket is filed: no Python in what a done brings (crates/aibd/src/dev_flow_new_python.rs,
# crates/aib-core/src/python.rs), the rules a claim and a review name, and a test that has not
# ended (dev_flow_steps.rs, dev_flow_tickets.rs). Each knife breaks one protection and must turn
# its own test red (scripts/knife.py: BITES only when the named test is among the failed).
# Run from the repo root. Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_new_python.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_new_python::tests::; }
kl() { python3 -I scripts/knife.py crates/aib-core/src/python.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-core --locked --lib python::tests::; }
kg() { python3 -I scripts/knife.py crates/aib-core/src/graph.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-core --locked --lib graph::tests::; }
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_tickets.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow; }
ku() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aibd --locked --lib dev_flow_; }
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_rulebook.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::template::; }
kp() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_template.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::template::; }

# DCK1 a file by its name is let through
kn '            _ if is_python(name) => "python",' '            _ if is_python(name) && name.is_empty() => "python",' \
   a_python_file_added_changed_or_renamed_is_refused
# DCK2 one that is the author's as it is, is refused
kn '        if had.get(name.as_bytes()) == Some(e) {' '        if had.get(name.as_bytes()) == Some(e) && name.is_empty() {' \
   python_taken_away_is_let_through
# DCK3 a submodule is read as a file that is not Python
kn '            "160000" => "submodule",' '            "160000" => continue,' \
   a_submodule_and_a_link_to_python_are_refused
# DCK4 where a link leads is not looked at
kn '            link_refused(name, &to).then_some("symlink")' '            (link_refused(name, &to) && name.is_empty()).then_some("symlink")' \
   a_submodule_and_a_link_to_python_are_refused
# DCK5 the first line is not looked at
kn '                FirstLine::Python => Some("python_line"),' '                FirstLine::Python => None,' \
   a_first_line_that_runs_python_is_refused
# DCK6 a first line cut short is let through
kn '                FirstLine::CutShort => return Err(CannotCheck::LongLine),' '                FirstLine::CutShort => None,' \
   what_cannot_be_read_is_not_passed
# DCK7 too many files: those over are not looked at
kn '    if names.len() > lim.files {' '    if names.len() > lim.files.saturating_mul(1_000_000) {' \
   what_cannot_be_read_is_not_passed
# DCK8 too much to read is read all the same
kn '        if total > lim.bytes || began.elapsed() > lim.time {' '        if began.elapsed() > lim.time {' \
   what_cannot_be_read_is_not_passed
# DCK9 an extension in capitals is not Python
kl '    let l = path.to_ascii_lowercase();' '    let l = String::from(path);' \
   a_name_is_python_by_its_end_in_any_case
# DCK10 a link by `\` or a drive is taken as a name on this platform
kl "    for part in to.split(['/', '\\\\']) {" "    for part in to.split(['/']) {" \
   a_link_to_python_or_out_of_the_repository_is_refused
# DCK11 a word of a setting that is not one it takes is kept
kg 'words_ok(w, |x| may.contains(&x)),' 'words_ok(w, |x| may.contains(&x) || !x.is_empty()),' \
   a_setting_is_its_kinds_and_within_its_limits
# DCK12 (R1) what the done brings is not looked at though the cell asks for it
ks '        if w.words(HAND_IN, RULES_CHECKED).any(|r| r == CHECK_R1) {' '        if w.words(HAND_IN, RULES_CHECKED).any(|r| r == CHECK_R1) && false {' \
   a_done_that_brings_python_is_not_taken
# DCK13 it is looked at in every rulebook
ks '        if w.words(HAND_IN, RULES_CHECKED).any(|r| r == CHECK_R1) {' '        if w.words(HAND_IN, RULES_CHECKED).any(|r| r == CHECK_R1) || true {' \
   a_rulebook_without_the_check_takes_the_done_as_before
# DCK14 a claim's rules are counted, not read
ks '        rules_in(&least, &[&form.rules])?;' '        if form.rules.len() < least.len() { rules_in(&least, &[&form.rules])?; }' \
   a_claim_without_the_rules_asked_for_is_refused
# DCK15 what a plan's review leaves for later is not counted as named
ks '            rules_in(&need, &[&r.rules, &r.rules_not_yet])?;' '            rules_in(&need, &[&r.rules])?;' \
   a_plans_review_names_every_rule_of_the_claim
# DCK16 the work's review may leave a rule for later
ks '        if !r.rules_not_yet.is_empty() {' '        if !r.rules_not_yet.is_empty() && false {' \
   the_works_review_names_the_claims_rules_and_a_pages
# DCK17 a page committed before the claim asks for no more rules
kt '    for k in ["files", "before_claim"] {' '    for k in ["files", "files"] {' \
   the_works_review_names_the_claims_rules_and_a_pages
# DCK18 a rule in both lists is taken
kt '!rule_ok(r.trim()) || both(r)) {' '!rule_ok(r.trim()) || (both(r) && false)) {' \
   a_plans_review_names_every_rule_of_the_claim
# DCK19 what AIB checks is not told to the AI before
kr '    list(&mut out, word(LABEL_CHECK, lang)?, &checks);' '    list(&mut out, word(LABEL_CHECK, lang)?, &checks[..0]);' \
   the_ai_reads_what_is_checked_before_it_files
# DCK20 the template asks AIB to check nothing
kp '            c.settings.push(((*key).to_owned(), Setting::Words(words)));' '            if key.is_empty() { c.settings.push(((*key).to_owned(), Setting::Words(words))); }' \
   a_done_that_brings_python_is_not_taken
# DCK21 (afb95 L1) one not ended is passed on another's green
kt '    let no_result = !running.is_empty() || !unheard.is_empty();' '    let no_result = !unheard.is_empty();' \
   a_test_still_running_is_not_passed_on_anothers_green
# DCK38 (afb95 on dd2055918 M1) the run that ended last is the last: an old green stands
ku crates/aibd/src/dev_flow_tickets.rs '    all.sort_by(|a, b| a.0.cmp(&b.0));' \
   '    all.sort_by(|a, b| a.0.len().cmp(&b.0.len()));' \
   the_last_run_of_a_command_is_the_one_begun_last
# DCK39 one not let run is counted as going on
ku crates/aibd/src/dev_flow_tickets.rs '        if p["refused"] == true {' \
   '        if p["refused"] == true && false {' \
   the_last_run_of_a_command_is_the_one_begun_last
# DCK40 (18992 on dd2055918 M1) run again into a file, it is another command
ku crates/aibd/src/dev_flow_tickets.rs '            (Some(a), Some(b)) => a == b,' \
   '            (Some(a), Some(b)) => a == b && self.command == other.command,' \
   a_pass_needs_each_test_commands_last_run_green
# DCK41 (afb95 r3 L1) a run of no test is a green one
kt '        Some(false) if r.none_ran => RunSeen::NoneRan,' \
   '        Some(false) if r.none_ran => RunSeen::Green,' \
   a_run_of_no_test_is_not_a_green_one
# ---- what a command is (aib-core runs.rs; afb95 on 26759c2bf L4) ----
ko() { python3 -I scripts/knife.py crates/aib-core/src/runs.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-core --locked --lib runs::tests::; }
# DCR1 (18992, afb95 on 26759c2bf M1) a test inside caffeinate cannot be told
ko '            "caffeinate" => after_flags(rest, &["-t", "-w"]),' \
   '            "caffeinate-" => after_flags(rest, &["-t", "-w"]),' \
   the_program_really_run_says_what_a_command_is
# DCR2 (M1) a test inside a program not known is not seen at all
ko '        n => other(n, args, depth),' '        n => other(n, args, depth).filter(|_| false),' \
   a_code_that_may_be_anothers_is_not_told
# DCR18 (18992 on 7ce3fe60a L1) behind it, cargo with a toolchain or a flag before `test` is not seen
ko '            "cargo" => cargo(its),' '            "cargo" => cargo(its).filter(|_| its[0] == "test" || its[0] == "nextest"),' \
   a_code_that_may_be_anothers_is_not_told
# DCR19 (afb95, 18992 12-13) node's tests run with any flag are told: a name typed wrong is green
ko '        clear: args.iter().all(|a| !flag(a) || plain(a)),' '        clear: at < args.len() || args.iter().any(|a| plain(a)),' \
   a_run_of_nodes_tests_is_told_only_when_all_of_them_ran
# DCR20 (18992 r2 M1) the word a flag takes is a script's name: a red run of the tests is none
ko "    let takes = |a: &str| flag(a) && !a.contains('=') && !alone_is.contains(&a);" \
   "    let takes = |a: &str| flag(a) && a.contains('=') && !alone_is.contains(&a);" \
   a_run_of_nodes_tests_is_told_only_when_all_of_them_ran
# DCR21 (afb95 M1) and those told something in NODE_OPTIONS
ko '                clear &= !first.to_ascii_uppercase().starts_with("NODE_");' \
   '                clear &= !first.is_empty();' \
   a_run_of_nodes_tests_is_told_only_when_all_of_them_ran
# DCR22 (afb95 L3) a script given the word --test is a run of the tests
ko '    if script || own.any(' '    if (script && at > args.len()) || own.any(' \
   a_run_of_nodes_tests_is_told_only_when_all_of_them_ran
# DCR23 (afb95 L3, the other way) `node --test` alone is never told
ko '        clear: args.iter().all(|a| !flag(a) || plain(a)),' \
   '        clear: args.iter().all(|a| !flag(a) || (plain(a) && a.is_empty())),' \
   a_run_of_nodes_tests_is_told_only_when_all_of_them_ran
# DCR24 (18992 L1) a run of a file told --help is no run, and its red goes unseen
ko '    let mut own = args.iter().take_while(|a| flag(a));' '    let mut own = args.iter();' \
   a_run_of_nodes_tests_is_told_only_when_all_of_them_ran
# DCR25 (18992 M1, afb95 M2) tests all skipped are taken as run: node counts them in `tests N`
ko '        if let Some((w @ ("pass" | "fail"), n)) = node {' \
   '        if let Some((w @ ("pass" | "fail" | "tests"), n)) = node {' \
   a_test_run_that_ran_no_test_is_told_by_what_it_printed
# DCR26 (18992 on 92c196820 L1) node's coloured summary is not read: no test run is green
ko '        out.push_str(before);' \
   "        out.push_str(before); out.push('.');" \
   a_test_run_that_ran_no_test_is_told_by_what_it_printed
# DCR27 (18992 on 92c196820 L2) `--test=false` beside `--test` is taken as changing nothing
ko '        Some((n, _)) => n != "--test" && NODE_PLAIN.contains(&n),' \
   '        Some((n, _)) => NODE_PLAIN.contains(&n),' \
   a_run_of_nodes_tests_is_told_only_when_all_of_them_ran

# DCR3 (M1, the other way) what only shows the words is a test
ko '    if SHOWS.contains(&name) {' '    if SHOWS.contains(&name) && depth > DEPTH {' \
   the_program_really_run_says_what_a_command_is
# DCR4 (afb95 L1) two folders' scripts of one name are one command
ko 'let who = if knives_file(first) { first } else { &name };' 'let who = &name;' \
   one_run_again_into_a_file_is_the_same_command
# DCR5 (afb95 L1) the words a text is given are left out: another argument is the same command
ko '            what: format!("{}{INSIDE}{}", run.what, rest.join(WORD)),' \
   '            what: run.what.clone(),' \
   one_run_again_into_a_file_is_the_same_command
# DCR6 `bash -n` is a run of the knives
ko "        if a.contains('n') {" "        if a.contains('n') && depth > DEPTH {" \
   the_program_really_run_says_what_a_command_is
# DCR7 (afb95 r3 N1) `ssh -f`: its 0 at once is the far test's
ko "            clear &= !own.contains('f');" "            clear &= !own.contains('f') || clear;" \
   a_code_that_may_be_anothers_is_not_told
# DCR8 (18992 on dd2055918 M1) where it prints to makes it another command
ko '            if !core::mem::take(&mut self.file) {' '            if !core::mem::take(&mut self.file) || true {' \
   one_run_again_into_a_file_is_the_same_command
# DCR9 a text four deep is read
ko '    if depth > DEPTH {' '    if depth > DEPTH + 1 {' \
   a_command_is_read_three_texts_deep_and_no_deeper
# DCR10 an output cut short says that no test ran
ko '    if output.contains("truncated") {' '    if output.contains("truncated ") {' \
   a_test_run_that_ran_no_test_is_told_by_what_it_printed
# DCR11 `cd a; cargo test`: the test is told though the folder was not entered
ko '        [cd, then] if lexed.between == ["&&"] && cd.len() == 2' \
   '        [cd, then] if !lexed.between.is_empty() && cd.len() == 2' \
   a_code_that_may_be_anothers_is_not_told
# DCR12 (18992 on 26759c2bf L2) the shell of codex on Windows is not read
ko 'n if n.ends_with("powershell")' 'n if n == "powershell"' \
   a_code_that_may_be_anothers_is_not_told
# DCR13 (afb95 L4) another seat's events are this one's
python3 -I scripts/knife.py crates/aib-store/src/lib.rs \
   '        let rows = st.query_map(params![low, event_type, seat, limit], |r| {' \
   '        let rows = st.query_map(params![low, event_type, if seat == "a" { "b" } else { seat }, limit], |r| {' \
   --expect-fail a_seats_events_since_a_time_are_read_from_near_it \
   -- cargo test -p aib-store --locked --test store a_seats_events_since_a_time_are_read_from_near_it
# DCR14 (18992 r3 L4) read from the time itself: one written a moment before by another clock is lost
python3 -I scripts/knife.py crates/aib-store/src/lib.rs "'-60 seconds'" "'-0 seconds'" \
   --expect-fail a_seats_events_since_a_time_are_read_from_near_it \
   -- cargo test -p aib-store --locked --test store a_seats_events_since_a_time_are_read_from_near_it
# DCR15 (afb95 L4) one more command than is read is let go by
kt '    if all.len() > COMMANDS_READ as usize {' '    if all.len() > COMMANDS_READ as usize + 1 {' \
   more_commands_than_are_read_are_not_read_at_all
# DCR16 (18992 on 26759c2bf L1) one that could never be told stops a pass as not heard
kt '    if !r.clear {' '    if !r.clear && r.unheard.is_none() {' \
   a_test_run_behind_a_pipe_or_a_second_line_cannot_be_told
# DCR17 (afb95 L3) commands not read: the person is not told why the task is still with its writer
ks '            self.tell_not_taken(f, seen.head.as_deref(), RUNS_NOT_READ, 0);' \
   '            let _ = RUNS_NOT_READ; // knife' \
   a_done_whose_commands_are_not_read_says_so

# ---- a cell whose tests AIB is to hear (§3; tests/heard.rs, tests/template.rs) ----
kh() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
# DCH1 an ok is taken whatever was heard
kh crates/aibd/src/dev_flow_steps.rs '                    self.tests_heard(r, o, knives)?;' \
   '                    let _ = self.tests_heard(r, o, knives); // knife' \
   an_ok_is_taken_once_every_test_heard_is_green
# DCH2 the other way: a not_ok needs green tests too
kh crates/aibd/src/dev_flow_steps.rs '                if ok {' '                if ok || r.run.is_none() {' \
   a_not_ok_and_a_cell_that_asks_for_nothing_are_taken_as_before
# DCH3 the runs of the cell before count
kh crates/aibd/src/dev_flow_steps.rs '        let ran = self.inspect.commands(r.seat, &step.at, r.now);' \
   '        let ran = self.inspect.commands(r.seat, AT_FIRST, r.now); const AT_FIRST: &str = "0"; // knife' \
   only_the_runs_of_this_cell_count
# DCH4 a knives cell takes a test alone
kh crates/aibd/src/dev_flow_tickets.rs '    let short = of(Some(Kind::Knives)).filter(|_| knives)?;' \
   '    let short = of(Some(Kind::Knives)).filter(|_| knives && ran.is_empty())?;' \
   a_knives_cell_needs_a_test_and_a_knife_script
# DCH5 and a knife script alone
kh crates/aibd/src/dev_flow_tickets.rs '    if let Some(short) = of(Some(Kind::Tests)) {' \
   '    if let Some(short) = of(Some(Kind::Tests)).filter(|_| !knives) {' \
   a_knives_cell_needs_a_test_and_a_knife_script
# DCH6 a seat AIB does not hear is named all the same
kh crates/aibd/src/dev_flow_api.rs '        if heard && !crate::dev_flow_receipt::is_heard(' \
   '        if heard && b.seat.is_empty() && !crate::dev_flow_receipt::is_heard(' \
   a_seat_aib_does_not_hear_is_not_named_for_it
# DCH7 and its row does not say so
kh crates/aibd/src/dev_flow_testers.rs 'json!(heard && !is_heard(self.store, seat)?);' 'json!(heard && is_heard(self.store, seat)?);' \
   a_seat_aib_does_not_hear_is_not_named_for_it
# DCH8 the template's cells take the tester's word
kh crates/aibd/src/dev_flow_template.rs '        proof: proof.map(|(_, w)| (*w).to_owned()),' \
   '        proof: proof.map(|(_, w)| (*w).to_owned()).filter(|_| part.is_empty()),' \
   its_cells_are_walked_one_by_one_on_tests_aib_heard
# DCH9 the tester is not told what AIB looks at
kh crates/aib-store/src/flow/custom.rs '        out.push_str(HEARD_WORDS);' '        out.push_str(&HEARD_WORDS[..0]);' \
   what_was_heard_is_shown

# ---- one run the person set aside, and from when the runs count (做法 打錯的測試指令由人放行 r3;
#      tests/run_asides.rs, tests/heard.rs, aib-store flow/run_asides.rs) ----
kx() { python3 -I scripts/knife.py crates/aib-store/src/flow/run_asides.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::run_asides::tests::; }
# DCA1 the one set aside is taken out first: an earlier green of the command stands for it
kt '    let mut last = last_runs(runs);' \
   '    let kept: Vec<TestRun> = runs.iter().filter(|r| !is_aside(r, asides)).cloned().collect(); let mut last = last_runs(&kept);' \
   set_aside_is_not_green
# DCA2 one said is said of every run
kt 'r.run.as_ref().is_some_and(|run| asides.contains(run))' 'r.run.is_some() && !asides.is_empty()' \
   the_same_command_run_again_is_counted_again
# DCA3 the review does not hear of it
ks '(pass, tk::short_but(&runs, &asides))' '(pass, tk::runs_short(&runs))' \
   a_mistyped_command_set_aside_does_not_stop_the_review
# DCA4 nor says what it went by
ks '        if !used.is_empty() {' '        if used.len() > 99 {' \
   a_mistyped_command_set_aside_does_not_stop_the_review
# DCA5 nor does the tester's cell
ks 'tk::not_heard(&ran, knives, &asides) else {' 'tk::not_heard(&ran, knives, &asides[..0]) else {' \
   a_run_set_aside_is_not_counted_in_the_testers_cell
# DCA6 one its command ran again since is set aside, for nothing
ks '            if !tk::last_runs(&runs).iter().any(its) {' '            if tk::last_runs(&runs).is_empty() {' \
   only_a_short_last_run_of_the_task_is_set_aside
# DCA7 a green one, or one that goes on
ks '            if !tk::may_put_aside(r) {' '            if r.command.is_empty() {' \
   only_a_short_last_run_of_the_task_is_set_aside
# DCA8 commands not read are told as no such run
ks '            Some(says) => no(StatusCode::CONFLICT, "cannot_check", says),' \
   '            Some(says) => no(StatusCode::NOT_FOUND, "run_missing", says),' \
   only_a_short_last_run_of_the_task_is_set_aside
# DCA9 a seat may say it
ku crates/aibd/src/dev_flow_custom.rs 'RECEIPT_AGAIN | NOT_RUN | PUT_ASIDE)' 'RECEIPT_AGAIN | NOT_RUN)' \
   only_a_short_last_run_of_the_task_is_set_aside
# DCA10 (afb95 on 7ce3fe60a L1) a claim filed again begins the runs anew
ks '        if !first {' '        if !first || !b.claim.is_empty() {' \
   a_claim_filed_again_hides_no_red_run
kx '                 ORDER BY rowid LIMIT 1",' '                 ORDER BY rowid DESC LIMIT 1",' \
   a_seats_runs_count_from_its_first_claim_or_the_last_done_sent_back
# DCA11 a claim from before the rule is counted by it, and an old red comes up
kt '.as_i64() >= Some(RUNS_FROM_FIRST)' '.as_i64() <= Some(RUNS_FROM_FIRST)' \
   a_claim_says_from_when_its_runs_are_counted
# DCA12 a done short still is nothing new, whatever ran since
ks '        let run_since = was_short && (ran_since || !short(&seen.runs));' \
   '        let run_since = was_short && !short(&seen.runs);' \
   a_short_done_is_handed_in_again_for_a_run_since
# DCA13 two runs of a command have one name
kt 'format!("{b}/{s}")' 'format!("{}/{s}", b.len())' \
   the_last_run_of_a_command_is_the_one_begun_last
# DCA14 the writer's own failed 自查 sends it back, and hides its red
kx "AND t.kind = 'review' AND t.who <> ?2" "AND t.kind = 'review'" \
   a_seats_runs_count_from_its_first_claim_or_the_last_done_sent_back
# DCA18 (18992 on 71c7e47d8 L1) from when it was sent back, not from its done: a red run between the
#       two is on no ticket
kx 'SELECT d.id, d.at FROM tickets d' \
   'SELECT d.id, (SELECT MAX(at) FROM ticket_checks) FROM tickets d' \
   a_seats_runs_count_from_its_first_claim_or_the_last_done_sent_back
# DCA20 (afb95 on f23660334 L1) a run that went on as the done was handed in is on no ticket
ks '        if let Some(done) = &b.back {' '        if let Some(done) = b.back.as_ref().filter(|d| d.is_empty()) {' \
   a_run_that_went_on_as_it_was_handed_in_counts_on_the_next
# DCA21 (afb95 on b3f151afa6 M1) that one ended green passes the next, with no test run since
kt '    let left = from.left.iter().filter_map(last).filter(|r| bad(r));' \
   '    let left = from.left.iter().filter_map(last).filter(|r| bad(r) || r.clear);' \
   what_was_green_before_it_was_sent_back_passes_nothing
# DCA25 its beginning on record is taken for a run going on, for good
kt '    let last = |n: &String| all.iter().rev().find(' '    let last = |n: &String| all.iter().find(' \
   what_was_green_before_it_was_sent_back_passes_nothing
# DCA22 (the same) so does any other from before
kt '    let since = inspect.commands(seat, &from.at, now)?;' \
   '    let first = from.left.iter().map(|n| began_of(n)).min().unwrap_or(&from.at);
    let since = inspect.commands(seat, first, now)?;' \
   what_was_green_before_it_was_sent_back_passes_nothing
# DCA23 (the same) the person cannot set aside the one that went on
ks '            let runs = match tk::ran_from(&*self.inspect, &seat, &since, now) {' \
   '            let runs = match self.inspect.commands(&seat, &since.at, now) {' \
   a_run_that_went_on_as_it_was_handed_in_counts_on_the_next
# DCA24 one whose command ran again before the done was handed in is heard of
kt '    let last = last_runs(&runs).into_iter();' '    let last = runs.iter();' \
   a_done_says_which_runs_went_on
# DCA19 (18992 on 71c7e47d8 L2) an old red one is not shown, and there is nothing to press
kt '    pick.sort_by_key(|i| !stops(last[*i]));' '    let _ = stops; // knife' \
   a_red_run_is_shown_past_many_green_ones
# DCA15 one named again counts from its claim of the time before
kx 'AND kind = ?2 AND at >= ?3 AND who' 'AND kind = ?2 AND at <> ?3 AND who' \
   a_seat_named_again_counts_from_its_claim_since
# DCA16 a run is set aside twice
kx '            if there {' '            if there && r.why.is_empty() {' a_run_is_set_aside_once_and_for_good
# DCA17 commands that are no test take the limit, and the tests are not seen
python3 -I scripts/knife.py crates/aib-store/src/lib.rs \
   "             AND json_type(payload, '\$.kind') IS NOT 'null' END" "             END" \
   --expect-fail a_seats_events_since_a_time_are_read_from_near_it \
   -- cargo test -p aib-store --locked --test store a_seats_events_since_a_time_are_read_from_near_it

# DCK35 (afb95 r3 M1) one whose result was not heard is passed on another's green
kt '    let no_result = !running.is_empty() || !unheard.is_empty();' '    let no_result = !running.is_empty();' \
   a_test_whose_result_was_not_heard_is_not_passed_on_anothers_green
# DCK36 (18992 r3 L1) one whose result was not heard is taken as 看不出, which stops nothing
kt '        return RunSeen::Unheard;' '        return RunSeen::Unclear;' \
   a_test_whose_result_was_not_heard_is_not_passed_on_anothers_green
# DCK22 the same work with the test run since is nothing new: refused for its record, it never gets on
ks '            let same = before.is_some() && before == seen.head && listed && !run_since;' '            let same = before.is_some() && before == seen.head && listed && (!run_since || true);' \
   a_test_still_running_is_not_passed_on_anothers_green
# DCK23 the same work is handed in again with no better record
ks '            let run_since = was_short && (ran_since || !short(&seen.runs));' '            let run_since = was_short;' \
   the_same_work_is_handed_in_again_only_for_a_test_record_it_had_not
# DCK27 (afb95 M1) a review filed before the small item is whole is not looked at
ks '        if kind != REVIEW_SELF {' '        if kind == REVIEW {' \
   a_review_before_the_small_item_is_whole_names_every_rule
# DCK28 two reviews of the work: the second asks for what the first does
ku crates/aibd/src/dev_flow_steps.rs '        let cells = cells.filter(move |c| here.is_none_or(|h| h.key == c.key));' \
   '        let cells = cells.filter(move |c| here.is_none_or(|h| h.kind == c.kind)).take(1);' \
   the_cell_the_task_is_in_says_what_it_asks_for
# DCK29 (afb95 L1) a claim that does not read back asks for nothing
ku crates/aibd/src/dev_flow_tickets.rs '        .map(|f| f.rules)' \
   '        .map_or_else(|| Some(Vec::new()), |f| Some(f.rules))' \
   a_record_that_does_not_read_back_is_not_read_as_empty
# DCK30 a done's list that is not there is one with no page in it
ku crates/aibd/src/dev_flow_tickets.rs '        for name in v[k]["value"].as_array()? {' \
   '        for name in v[k]["value"].as_array().into_iter().flatten() {' \
   a_record_that_does_not_read_back_is_not_read_as_empty
# DCK31 what is checked of a review is not told where the early ones are filed
kr '    if cell.kind == "lookback" {' '    if cell.kind == "lookback" && cell.key.is_empty() {' \
   the_ai_reads_what_is_checked_before_it_files
# DCK32 a hand-in not taken is not on the card
ks '        self.tell_not_taken(f, seen.head.as_deref(), BRINGS_PYTHON, found.len());' '' \
   a_done_that_brings_python_is_not_taken
# DCK33 each try at the same work is a line of its own
ks '            event_id: format!("{of}:{}:{why}", head.unwrap_or("none")),' \
   '            event_id: format!("{of}:{}:{why}:{}", head.unwrap_or("none"), f.id),' \
   a_done_that_brings_python_is_not_taken
# the page
nt() { python3 -I scripts/knife.py "$1" "$2" "$3" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DCK24 a fixed cell's checks are not offered
nt apps/web/dist/dev-flow.js "k = [g.palette, g.fixed].map(" "k = [g.palette].map("
# DCK25 a list with nothing ticked is sent empty
nt apps/web/dist/dev-flow.js "if (all.length) E.settings[sk.key] = all; else" "if (all) E.settings[sk.key] = all; else"
# DCK26 a test that has not ended is shown as one that cannot be told
nt apps/web/dist/dev-flow.js "running: 'r_running', unheard: 'r_unheard', none" "running: 'r_unclear', unheard: 'r_unheard', none"
# DCK37 one whose result was not heard is shown as one that cannot be told
nt apps/web/dist/dev-flow.js "running: 'r_running', unheard: 'r_unheard', none" "running: 'r_running', unheard: 'r_unclear', none"
# DCK34 one not taken is shown as some other line
nt apps/web/dist/dev-flow-card.js "if (l.what === 'not_taken') return" "if (l.what === 'not_took') return"
# DCK0 the control: a change to a comment only must leave every test of it green (R18)
python3 -I - crates/aibd/src/dev_flow_new_python.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// A file the hand-in may not bring, and why."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DCK0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    runs = [subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib",
                            "dev_flow_new_python::tests::"], capture_output=True, text=True)]
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = "".join(p.stdout + p.stderr for p in runs)
ran = sum(1 for ln in out.splitlines()
          if ln.startswith("test dev_flow_new_python::tests::") and ln.rstrip().endswith("ok"))
ok = all(p.returncode == 0 for p in runs) and ran >= 7
print(f"KNIFE DCK0 control: {'GREEN' if ok else 'RED'} rcs={[p.returncode for p in runs]} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
