#!/usr/bin/env bash
# aib-knives: os=unix
# GC1–GC10 (08de5 12-02; ebab8 12:42 item four, fc7f9 saw it; 12:48; f163c / 3e53b L1): a gate
# answer is read whole up to a plan's most sites (100 x 4 lines); past MAX_ANSWER bytes or MAX_LINES
# lines gate_read says ez2_answer_too_long (ssh stopped once full) instead of a cut list; a site
# line that cannot be read is a row with no button, never skipped, never failing the whole list.
# Each, broken, turns its test red.
# Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
gc() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail a_full_plan_of_sites_is_read_whole_and_past_the_limit_is_said \
  -- cargo test -p aibd --locked --lib ez2_host::tests::a_full_plan_of_sites_is_read_whole_and_past_the_limit_is_said; }
gs() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail say_reads_one_byte_past_the_limit \
  -- cargo test -p aibd --locked --lib ez2_host::tests::say_reads_one_byte_past_the_limit; }
gu() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail unreadable_site_lines_become_rows_without_buttons \
  -- cargo test -p aibd --locked --lib ez2_host::tests::unreadable_site_lines_become_rows_without_buttons; }
# GC1 the line limit back to 64: a full plan's sites list is cut after 16 sites
gc 'const MAX_LINES: usize = 512;' \
   'const MAX_LINES: usize = 64; // knife'
# GC2 the byte limit back to 16 KiB: a full plan's answer does not fit
gc 'const MAX_ANSWER: u64 = 160 * 1024;' \
   'const MAX_ANSWER: u64 = 16 * 1024; // knife'
# GC3 too_long counts bytes only: one line past MAX_LINES is cut without a word
gc '    out.len() as u64 > MAX_ANSWER || String::from_utf8_lossy(out).lines().count() > MAX_LINES' \
   '    out.len() as u64 > MAX_ANSWER // knife'
# GC4 gate_read hands back the cut list instead of ez2_answer_too_long
gc '        return Err("ez2_answer_too_long");' \
   '        // knife'
# GC5 say reads exactly its cap: a longer answer looks exactly full and passes (anchored again on
# say's cap, 18992 12-11 read-by-card; the same break)
gs '            let _ = out.take(cap + 1).read_to_end(&mut bytes);' \
   '            let _ = out.take(cap).read_to_end(&mut bytes); // knife'
# GC6 say does not stop ssh once full: ssh ignores SIGPIPE, so a long answer waits out RUN_SECS
gs '        if full.load(std::sync::atomic::Ordering::Relaxed) {' \
   '        if false && full.load(std::sync::atomic::Ordering::Relaxed) { // knife'
# GC7 a site line with a domain domain_ok refuses is skipped without a word
gu '            } else if !domain_ok(d) {' \
   '            } else if false && !domain_ok(d) { // knife'
# GC8 a site line of the wrong shape is skipped without a word
gu '        } else if l == "site" || l.starts_with("site ") {' \
   '        } else if false && (l == "site" || l.starts_with("site ")) { // knife'
# GC9 an unreadable line fails the whole list instead of being one row
gu '    for i in 0..unreadable.max(lost.len()) {' \
   '    if unreadable > 0 { return Value::Array(Vec::new()); } for i in 0..unreadable.max(lost.len()) { // knife'
# GC10 the unreadable row loses its public code (the owner cannot tell operations which site)
gu '            r["site_code"] = json!(c);' \
   '            r["site_code"] = json!(c.to_uppercase()); // knife'
echo KNIVES-OK
