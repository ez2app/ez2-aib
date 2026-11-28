#!/usr/bin/env bash
# aib-xtask aibd-spawn knives (DECISION-guide-nonblocking-ebab8-1128 §七-3, 90856 11-28).
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh).
# Run from the repo root. Each knife must turn its own test red.
#
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ns() { python3 -I scripts/knife.py xtask/src/aibd_spawn.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "aibd_spawn::tests::$3"; }
# NS1 a spawn in a test module counts (every file with tests would need a row)
ns '        if !is_cfg_test(&m.attrs) {' '        if !is_cfg_test(&[]) {' test_code_does_not_count_and_a_macro_body_does
# NS2 a Command::new inside a macro body is not seen
ns '        self.0 += tokens_spawn(m.tokens.clone());' '        self.0 += tokens_spawn(m.tokens.clone().into_iter().take(0).collect());' test_code_does_not_count_and_a_macro_body_does
# NS3 a new spawning file without a row passes
ns '        if !list.iter().any(|r| &r.path == path) {' '        if list.is_empty() && !list.iter().any(|r| &r.path == path) {' an_unlisted_spawn_a_stale_row_and_a_new_get_row_are_refused
# NS4 a row for a file that no longer spawns stays
ns '        if !spawning.contains_key(&r.path) {' '        if spawning.is_empty() && !spawning.contains_key(&r.path) {' an_unlisted_spawn_a_stale_row_and_a_new_get_row_are_refused
# NS5 a pull request lists its own new GET-path spawn as get
ns '            if r.category == "get" && !was_get {' '            if r.category == "get" && !was_get && b.is_empty() {' an_unlisted_spawn_a_stale_row_and_a_new_get_row_are_refused
# NS6 any word is a category
ns '                if !path.is_empty() && CATEGORIES.contains(cat) && !why.trim().is_empty() =>' '                if !path.is_empty() && !cat.is_empty() && !why.trim().is_empty() =>' the_list_has_three_fields_a_known_category_and_no_twice
# NS7 a file listed twice (two categories) is taken
ns '                if out.iter().any(|r| r.path == *path) {' '                if out.is_empty() && out.iter().any(|r| r.path == *path) {' the_list_has_three_fields_a_known_category_and_no_twice
# NS8 test code under cfg(all(test, ...)) counts (11-28 seat_fetch.rs tests)
ns '        syn::Meta::List(l) if l.path.is_ident("all") => l' '        syn::Meta::List(l) if l.path.is_ident("all_never") => l' test_code_does_not_count_and_a_macro_body_does
