#!/usr/bin/env bash
# aib-knife's verdicts match knife.py where knife.py moved first (TODO-knife-xtask r2 items 2 and 7, 18992 12-12):
# a test that could not run here (no node) is never a bite, never survived and never a green noop (KP1, KP2, KP5),
# and every bite prints where it went red and why (KP3, KP4). Pure code: every OS. Run from the repo root.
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
