#!/usr/bin/env bash
# aib-knives: os=unix
# 18992 12-17 r45 winsampler: `aib-lease sample-loop` (PROPOSAL-host-windows-read-18992-1217; afb95
# REVIEW-r45-18992-top appendix 2). Target crates/aib-lease/src/sampler.rs. Run from the repo root.
set -eu
ws() { python3 -I scripts/knife.py crates/aib-lease/src/sampler.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-lease --locked --lib "$3"; }
# WS1 the first round reports CPU (there is nothing to compare it with yet)
ws '        let cpu_pct = (self.rounds > 0).then(|| self.sys.global_cpu_usage());' \
   '        let cpu_pct = (self.rounds < u64::MAX).then(|| self.sys.global_cpu_usage()); // knife' \
   the_real_system_gives_cpu_from_the_second_round
# WS2 `p` answers a whole round (a Windows machine has no lease and no clean plan)
ws '            "p" => Vec::new(),' \
   '            "p" => round_lines(&src.read()), // knife' \
   the_loop_answers_s_and_p_and_ends_at_any_other_word
# WS3 an unknown word does not end the loop
ws '            _ => return 0,' \
   '            _ => Vec::new(), // knife' \
   the_loop_answers_s_and_p_and_ends_at_any_other_word
# WS4 no hello first (the caller would write before the program runs)
ws '    if say(out, &[HELLO.to_owned()]).is_err() {' \
   '    if say(out, &[HELLO.to_owned()][..0]).is_err() { // knife' \
   the_loop_answers_s_and_p_and_ends_at_any_other_word
# WS5 a number not read is printed as 0
ws '    if let Some(p) = r.cpu_pct.filter(|p| p.is_finite()) {' \
   '    if let Some(p) = r.cpu_pct.or(Some(0.0)).filter(|p| p.is_finite()) { // knife' \
   the_loop_answers_s_and_p_and_ends_at_any_other_word
