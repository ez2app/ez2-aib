#!/usr/bin/env bash
# aib-knives: os=any
# aib-knife ci-watch (PV22 甲段 A7, 001c4 12-17): a finished job's log is read once per attempt and
# kept, a running one never; MISSES, SURVIVED and a red in a green job are red; what cannot be read
# is never green; GitHub's echo of the step's script and a test's own tail are not knife lines.
# Each knife breaks one rule and must turn its own test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cw() { python3 -I scripts/knife.py crates/aib-knife/src/ciwatch.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib "ciwatch::tests::$3"; }
# KCW0 control: a comment changes, every ci-watch test stays green
cargo run -q --locked -p aib-xtask -- knife-control --name KCW0 \
  --mark crates/aib-knife/src/ciwatch.rs "/// One knife (or script) the log says is red." \
  --run 'test ciwatch::tests::=5' \
  -- cargo test -p aib-knife --locked --lib ciwatch::tests
# KCW1 the cache file is named without the attempt: a re-run's jobs land on the first attempt's file
cw 'format!("{job_id}-{attempt}.json")' 'format!("{job_id}-{}.json", attempt.min(1))' \
  the_cache_is_this_job_and_attempt_or_nothing
# KCW2 a cache file of another attempt is taken as this one's
cw 'if n("v")? != CACHE_VERSION || n("job_id")? != job_id || n("attempt")? != attempt {' \
   'if n("v")? != CACHE_VERSION || n("job_id")? != job_id || n("attempt")? == attempt + 99 { // knife' \
  the_cache_is_this_job_and_attempt_or_nothing
# KCW3 a running job's half log is read and kept
cw 'if job.status != "completed" {' 'if job.status == "never" { // knife' \
  a_finished_log_is_read_once_per_attempt_and_a_running_one_never
# KCW4 a knife.py MISSES is not red
cw '} else if said.starts_with("MISSES") {' '} else if said.starts_with("MISSES-NEVER") { // knife' \
  knife_lines_of_both_runners_are_counted_and_reds_go_to_their_script
# KCW5 a job whose log could not be read counts as green
cw '} else if jobs.iter().any(|(_, s)| matches!(s, Seen::Unreadable(_))) || jobs.is_empty() {' \
   '} else if jobs.is_empty() { // knife' \
  only_a_whole_green_look_is_zero
# KCW6 a red knife in a job GitHub calls green is not red
cw '!matches!(job.conclusion.as_str(), "success" | "neutral" | "skipped") || !k.reds.is_empty()' \
   '!matches!(job.conclusion.as_str(), "success" | "neutral" | "skipped") || k.reds.len() > 99 // knife' \
  only_a_whole_green_look_is_zero
# KCW7 GitHub's echo of the step's own script is read as knife lines
cw 'if rest.starts_with("\u{1b}[36;1m") {' 'if rest.starts_with("\u{1b}[36;1mNEVER") { // knife' \
  knife_lines_of_both_runners_are_counted_and_reds_go_to_their_script
# KCW8 a test's own tail (under a NOT-FALLEN) is read as knife lines
cw '            skip = n;' '            skip = n.min(0); // knife' \
  knife_lines_of_both_runners_are_counted_and_reds_go_to_their_script
# KCW9 the knife's own line (k012@L41) is not used: the one command loses its line
cw 'match r.line().or(line) {' 'match line { // knife' \
  a_red_says_the_one_command_only_with_a_line
# KCW10 a test two knives share is put on the first of them
cw '[one] => Some(*one),' '[one, ..] => Some(*one), // knife' \
  a_red_says_the_one_command_only_with_a_line
# KCW11 a look with a job still running ends 0
cw '} else if jobs.iter().any(|(_, s)| matches!(s, Seen::Running)) {' \
   '} else if jobs.iter().any(|(_, s)| matches!(s, Seen::Running)) && jobs.is_empty() { // knife' \
  only_a_whole_green_look_is_zero
