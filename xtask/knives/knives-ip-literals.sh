#!/usr/bin/env bash
# aib-xtask ip-literals knives (12-22, the Rust check that replaced scripts/check-ip-literals.py).
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh).
# Run from the repo root. Each knife must turn its own test red.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ip() { python3 -I scripts/knife.py xtask/src/ip_literals.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked --bin aib-xtask "ip_literals::tests::$3"; }
# IP0 control: a comment changes, the unit tests stay green
cargo run -q --locked -p aib-xtask -- knife-control --name IP0 \
  --mark xtask/src/ip_literals.rs '/// One address outside the allowed ranges.' \
  --run 'test ip_literals::tests::=6' \
  -- cargo test -p aib-xtask --locked --bin aib-xtask ip_literals::tests::
# IP1 the whole shared range is let through, not only the sample slice (too loose)
ip '        || (a, b, c) == (100, 64, 0)' '        || (a, b) == (100, 64)' every_sample_reads_as_it_should
# IP2 a documentation range is refused (too strict)
ip '(192, 0, 2) | (198, 51, 100) | (203, 0, 113)' '(192, 0, 2) | (198, 51, 100)' every_sample_reads_as_it_should
# IP3 a longer dotted number is read as an address
ip "        || (next == Some(b'.') && is(then, u8::is_ascii_digit))" '        || false' every_sample_reads_as_it_should
# IP4 the dashed form is not read
ip "        (b'-', dashed)," "        (b'~', dashed)," every_sample_reads_as_it_should
# IP5 numbers inside an SVG path are read as addresses
ip '            if !in_svg(i) && o.iter()' '            if o.iter()' every_sample_reads_as_it_should
# IP6 an IPv6 network written with two groups passes
ip '        && (network || s.ends_with("::")' '        && (network && false || s.ends_with("::")' every_sample_reads_as_it_should
# IP7 the whole unique-local range is let through
ip '        || g[..4] == [0xfd00, 0, 0, 0]' '        || g[0] & 0xfe00 == 0xfc00' every_sample_reads_as_it_should
# IP8 the marker does nothing (a kept line turns the check red)
ip '        let marked = line.contains(MARKER);' '        let marked = false && line.contains(MARKER);' a_marked_line_is_kept_and_listed
# IP9 an address outside is printed but the check stays green
ip '    Ok((out, u8::from(!bad.is_empty())))' '    Ok((out, u8::from(!bad.is_empty() && false)))' a_tree_with_an_address_outside_is_red_and_says_where
# IP10 a tree where git lists nothing passes
ip '    if files.is_empty() {' '    if files.is_empty() && false {' nothing_listed_is_not_green
# IP11 started in a folder it reads that folder only
ip '    match check(&Path::new(root).join(up)) {' '    match check(&Path::new(root).join(up.replace("../", ""))) {' started_in_a_folder_it_checks_the_whole_repo
# IP12 files that are listed and not there are green
ip '    if !there {' '    if !there && false {' nothing_listed_is_not_green
