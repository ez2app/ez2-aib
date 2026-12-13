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
ks '            let run_since = was_short && !short(&seen.runs);' '            let run_since = was_short;' \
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
