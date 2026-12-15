#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# SN1-SN6 (001c4 12-10, DESIGN-gate-signed-ops 12.4): the name of a person let in by ssh holds only what can be read as it
# is, and two that read alike are one. Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py crates/aib-cloud/src/sshname.rs "$1" "$2" --expect-fail "sshname::tests::$3" \
        -- cargo test -p aib-cloud --locked --lib "sshname::tests::$3"; }
# SN1 one character more
k '        && name.chars().count() <= MAX_CHARS' '        && name.chars().count() <= MAX_CHARS + 1 // knife' a_name_is_one_to_24_characters_of_the_scripts_taken
# SN2 any character at all
k '        && name.chars().all(|c| letter(c) || joins(c))' '        && name.chars().all(|c| letter(c) || joins(c) || !c.is_ascii()) // knife' a_name_is_one_to_24_characters_of_the_scripts_taken
# SN3 a name of marks alone
k '        && name.chars().any(letter)' '        && name.chars().any(|c| letter(c) || joins(c)) // knife' a_name_is_one_to_24_characters_of_the_scripts_taken
# SN4 a space nobody sees
k '    !spaced' '    (!spaced || name.len() > 1) // knife' a_name_is_one_to_24_characters_of_the_scripts_taken
# SN5 one space more is another person
k '            .filter(|c| !joins(*c))' '            .filter(|c| !joins(*c) || *c == '"' '"') // knife' two_names_that_read_alike_are_one
# SN6 a capital is another person
k '            .flat_map(char::to_lowercase)' '            .flat_map(core::iter::once) // knife' two_names_that_read_alike_are_one
