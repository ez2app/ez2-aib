#!/usr/bin/env bash
# aib-knives: os=unix   # nothing in its tests is macOS only (Windows not_yet_windows_verified)
# knifeguard (r45, 001c4 12-18; DESIGN-r45-knife-fleet-receipt-001c4-1217 §11.4, afb95 appendix 1 L1 / N1): with
# timesave-fleet on, a knife run outside aib-xtask knife-fleet is refused. KN* break a refusal (the run
# gets through, its test turns red); KP* break a let-through (reading, bash -n, the fleet's lease, the
# switch off or not read get refused, their test turns red). Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ku() { python3 -I scripts/knife.py crates/aib-seathook/src/knifeguard.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-seathook --locked --lib "knifeguard::tests::$3"; }
ki() { python3 -I scripts/knife.py crates/aib-seathook/src/knifeguard.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-seathook --locked --test knifeguard "$3"; }
# KN0 control: a comment changes, the 5 unit tests and the 3 binary tests stay green
cargo run -q --locked -p aib-xtask -- knife-control --name KN0 \
  --mark crates/aib-seathook/src/knifeguard.rs '/// The switch from the text of switches.json' \
  --run 'test knifeguard::tests::=5' \
  -- cargo test -p aib-seathook --locked --lib knifeguard::tests:: \
  --then --run 'test =3' \
  -- cargo test -p aib-seathook --locked --test knifeguard
# KN1 bash <knife script> let through
ku '.find(|a| is_knife_script(a) || is_knife_name(a))' \
        '.find(|a| (is_knife_script(a) && a.is_empty()) || is_knife_name(a))' \
  knife_runs_outside_the_fleet_are_refused
# KN2 timeout in front hides the shell
ku '            "timeout" | "gtimeout" => {' \
        '            "gtimeout" => { // knife' \
  knife_runs_outside_the_fleet_are_refused
# KN3 ssh m '... bash <knife script>' let through
ku '    if b == "ssh" && depth < 3 {' \
        '    if b == "ssh" && depth > 3 { // knife' \
  knife_runs_outside_the_fleet_are_refused
# KN4 python3 scripts/knife.py let through
ku '.ends_with("scripts/knife.py"))' \
        '.ends_with("scripts/knife.py") && a.is_empty())' \
  knife_runs_outside_the_fleet_are_refused
# KN5 a knife lease not starting knife-fleet: let through
ku '            if about_knives && !what.starts_with("knife-fleet:") {' \
        '            if about_knives && !what.starts_with("knife-fleet:") && what.is_empty() { // knife' \
  knife_runs_outside_the_fleet_are_refused
# KN6 a knife script run by its path let through
ku '    if is_knife_script(&prog) ||' \
        '    if (is_knife_script(&prog) && prog.is_empty()) ||' \
  knife_runs_outside_the_fleet_are_refused
# KN7 (binary) the refusal not given: exit 0
ki '    if !on || !mentions(cmd) {' \
        '    if on || !mentions(cmd) { // knife' \
  on_refuses_with_the_designed_words_and_logs
# KP1 reading a knife script (cat / grep / sed -n / head / shasum / diff, ssh … grep) refused
ku '    if is_knife_script(&prog) ||' \
        '    if is_knife_script(&prog) || args.iter().any(|a| is_knife_script(a)) ||' \
  reading_checking_and_the_fleet_pass
# KP2 bash -n refused
ku '        if opts.iter().any(|o| o.as_str() == "-n") {' \
        '        if opts.iter().any(|o| o.as_str() == "-n") && opts.is_empty() { // knife' \
  reading_checking_and_the_fleet_pass
# KP3 the fleet's own lease (knife-fleet:) refused
ku '            if about_knives && !what.starts_with("knife-fleet:") {' \
        '            if about_knives && (!what.starts_with("knife-fleet:") || !what.is_empty()) { // knife' \
  reading_checking_and_the_fleet_pass
# KP4 the switch off still refuses
ku '    if !on || !mentions(cmd) {' \
        '    if (!on && cmd.is_empty()) || !mentions(cmd) { // knife' \
  with_the_switch_off_nothing_is_refused
# KP5 no switch file counts as on
ku '        return Ok(false);' \
        '        return Ok(true); // knife' \
  with_the_switch_off_nothing_is_refused
# KP6 (afb95 L1) a switch file not read refuses instead of letting this rule through
ku '        Err(e) => return Outcome::PassNotRead(e),' \
        '        Err(e) => return Outcome::Block(e), // knife' \
  its_own_failure_lets_this_rule_pass
# KP7 (binary, afb95 L1) the same on the real binary with a broken switches.json
ki '        Err(e) => return Outcome::PassNotRead(e),' \
        '        Err(e) => return Outcome::Block(e), // knife' \
  a_broken_switch_file_passes_this_rule_only
# KN8 (afb95 L1) zsh -lc '… sh <knife script>' not split
ku '        if dash_c {' \
        '        if dash_c && depth > 9 { // knife' \
  knife_runs_outside_the_fleet_are_refused
# KN9 (afb95 L2) bash knives-x.sh after cd …/knives let through
ku '.find(|a| is_knife_script(a) || is_knife_name(a))' \
        '.find(|a| is_knife_script(a) || (is_knife_name(a) && a.is_empty()))' \
  knife_runs_outside_the_fleet_are_refused
# KN10 (afb95 L2) ./knives-x.sh after cd …/knives let through
ku '(prog.starts_with("./") && is_knife_name(&prog[2..]))' \
        '(prog.starts_with("./") && is_knife_name(&prog[2..]) && prog.is_empty())' \
  knife_runs_outside_the_fleet_are_refused
# KP8 (afb95 L1, let-through) every bash -c text refused (bash -c 'grep … knives-x.sh')
ku '            let Some(text) = args.get(opts.len()) else {' \
        '            let Some(text) = args.get(opts.len()).map(|_| "bash knives-x.sh") else { // knife' \
  reading_checking_and_the_fleet_pass
# KP9 (afb95 L2, let-through) any name with knives in it counts (bash notes-knives.sh)
ku '&& w.starts_with("knives-") &&' \
        '&& w.contains("knives") &&' \
  reading_checking_and_the_fleet_pass
