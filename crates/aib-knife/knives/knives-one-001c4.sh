#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knife one (PV22 甲段 A1, 001c4 12-17): one knife run alone is put in one of Andy's four kinds
# (baseline red / survives every time / out of date / flaky), with its baseline before and after.
# Each knife breaks one rule and must turn its own test red. Unix only: the end-to-end test runs sh.
# Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
on() { python3 -I scripts/knife.py crates/aib-knife/src/one.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib "one::tests::$3"; }
e2e() { python3 -I scripts/knife.py crates/aib-knife/src/runner.rs "$1" "$2" \
         --expect-fail one_knife_alone_is_put_in_its_kind \
         -- cargo test -p aib-knife --locked --test one one_knife_alone_is_put_in_its_kind; }
# KONE0 control: a comment changes, every one test stays green
cargo run -q --locked -p aib-xtask -- knife-control --name KONE0 \
  --mark crates/aib-knife/src/one.rs '/// Which knife of a script a name picks: its own name (`k065@L236`), or its line (`L236`,' \
  --run 'test one::tests::=3' \
  -- cargo test -p aib-knife --locked --lib one::tests
# KONE1 an anchor found 0 times is not out of date (only 2 or more is)
on '    if anchor != 1 {' '    if anchor > 1 { // knife' \
  a_knife_is_put_in_one_of_four_kinds_or_none
# KONE2 a baseline red only after the knife ran is not kind 1
on '    if *before != Noop::Green || after.is_some_and(|a| *a != Noop::Green) {' \
   '    if *before != Noop::Green || after.is_some_and(|a| *a != Noop::Green && false) { // knife' \
  a_knife_is_put_in_one_of_four_kinds_or_none
# KONE3 runs that never bit, mixed, are called flaky
on '    } else if bit > 0 && bit + survived + not_fallen == n {' \
   '    } else if bit + survived + not_fallen == n { // knife' \
  a_knife_is_put_in_one_of_four_kinds_or_none
# KONE4 a knife that survives every run is not kind 2
on '    } else if survived == n {' '    } else if survived == n && n > 3 { // knife' \
  a_knife_is_put_in_one_of_four_kinds_or_none
# KONE5 a line is matched as a suffix: "3" picks the knife on line 123
on '            n == w || (by_line && n.rsplit_once("@L").is_some_and(|(_, l)| l == line))' \
   '            n == w || (by_line && n.rsplit_once("@L").is_some_and(|(_, l)| l.ends_with(line))) // knife' \
  a_knife_is_picked_by_its_name_or_its_line_and_only_when_one_matches
# KONE6 (runner) the baseline after the knife is not looked at
e2e '            after = Some(base(&place, "AFTER")?);' \
    '            after = Some(base(&place, "AFTER")?).filter(|_| false); // knife'
# KONE7 (runner) the knife runs once, whatever --times says
e2e '            for i in 1..=times.max(1) {' '            for i in 1..=times.min(1) { // knife'
