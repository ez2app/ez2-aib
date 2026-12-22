#!/usr/bin/env bash
# aib-knives: os=unix
# requires_aib (crates/aib-plugin/src/requires.rs; DESIGN-four-plugins-delta-1222-r3 §2). Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kr() { python3 -I scripts/knife.py crates/aib-plugin/src/requires.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-plugin --locked --lib "$3"; }
kl() { python3 -I scripts/knife.py crates/aib-plugin/src/lib.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-plugin --locked --test plugin "$3"; }
# RQ1 numbers compared as text: preview.9 is after preview.25
kr '                    (Part::Number(x), Part::Number(y)) => x.cmp(y),' \
   '                    (Part::Number(x), Part::Number(y)) => x.to_string().cmp(&y.to_string()), // knife' \
   versions_are_compared_by_number_not_as_text
# RQ2 a preview is after its release
kr '        (true, false) => Ordering::Greater,' '        (true, false) => Ordering::Less, // knife' \
   versions_are_compared_by_number_not_as_text
# RQ3 a number with a zero in front is read
kr "        && (s.len() == 1 || !s.starts_with('0'));" '        && !s.is_empty(); // knife' \
   a_form_it_does_not_know_is_an_error_not_a_yes
# RQ4 a plugin that needs a newer AIB is run
kl '    if let Some(want) = &m.requires_aib {' '    if let Some(want) = m.requires_aib.as_ref().filter(|_| false) { // knife' \
   a_command_runs_only_when_every_question_is_answered_yes_and_each_no_has_its_word
