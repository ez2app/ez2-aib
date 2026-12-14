#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SW1-SW5 (18992 12-10, DESIGN-stop-ADD-sshuser r4 2): a stopped list a later version wrote is read, its `replaced` and
# `lost` lines stop the computer they name and nobody else, and stay. Each knife must turn its test red. Run from the
# repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py crates/aib-cloud-host/src/stoplist.rs "$1" "$2" \
        --expect-fail stoplist::tests::a_reason_stops_its_computer_and_stays_on_the_list \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host stoplist::tests::a_reason_stops_its_computer_and_stays_on_the_list; }
# SW1 the word `lost` is not known: the whole list is not read, and nobody comes in
k '            "lost" => Kind::Lost,' '            "lost-" => Kind::Lost, // knife'
# SW2 nor is `replaced`
k '            "replaced" => Kind::Replaced,' '            "replaced-" => Kind::Replaced, // knife'
# SW3 a reason without its `computer` line stops nobody
k '        of_a_computer.iter().any(|k| self.has(*k, id))' \
  '        of_a_computer.iter().take(1).any(|k| self.has(*k, id)) // knife'
# SW4 a reason stops every computer
k '        of_a_computer.iter().any(|k| self.has(*k, id))' \
  '        self.rows.iter().any(|r| of_a_computer.contains(&r.kind) && (r.value == id || r.kind != Kind::Computer)) // knife'
# SW5 a reason with anything for its computer is read
k '            Kind::Computer | Kind::Replaced | Kind::Lost => computer_ok(value),' \
  '            Kind::Computer | Kind::Replaced | Kind::Lost => computer_ok(value) || self != Kind::Computer, // knife'
