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
ns '        self.0.n += tokens_spawn(m.tokens.clone());' '        self.0.n += tokens_spawn(m.tokens.clone().into_iter().take(0).collect());' test_code_does_not_count_and_a_macro_body_does
# NS3 a new spawning file without a row passes
ns '        if !list.iter().any(|r| &r.path == path) {' '        if list.is_empty() && !list.iter().any(|r| &r.path == path) {' an_unlisted_spawn_a_stale_row_and_a_new_get_row_are_refused
# NS4 a row for a file that no longer spawns stays
ns '        match spawning.get(&r.path) {' '        match spawning.get(&r.path).or(Some(&r.n)) {' an_unlisted_spawn_a_stale_row_and_a_new_get_row_are_refused
# NS5 a pull request lists its own new GET-path spawn as get
ns '            if r.category == "get" && !was_get {' '            if r.category == "get" && !was_get && b.is_empty() {' an_unlisted_spawn_a_stale_row_and_a_new_get_row_are_refused
# NS6 any word is a category
ns '                    && CATEGORIES.contains(cat)' '                    && !cat.is_empty()' the_list_has_four_fields_a_known_category_a_count_and_no_twice
# NS7 a file listed twice (two categories) is taken
ns '                if out.iter().any(|r| r.path == *path) {' '                if out.is_empty() && out.iter().any(|r| r.path == *path) {' the_list_has_four_fields_a_known_category_a_count_and_no_twice
# NS8 test code under cfg(all(test, ...)) counts (11-28 seat_fetch.rs tests)
ns '        syn::Meta::List(l) if l.path.is_ident("all") => l' '        syn::Meta::List(l) if l.path.is_ident("all_never") => l' test_code_does_not_count_and_a_macro_body_does
# NS9 an act / bg row whose file builds one more Command::new passes (3e53b L1)
ns '            Some(n) if *n != r.n => bad.push(format!(' '            Some(n) if *n != r.n && list.is_empty() => bad.push(format!(' an_unlisted_spawn_a_stale_row_and_a_new_get_row_are_refused
# NS10 the count may be missing, zero or a word
ns '                    && n.parse::<usize>().is_ok_and(|n| n > 0)' '                    && !n.is_empty()' the_list_has_four_fields_a_known_category_a_count_and_no_twice
# NS11 use … Command as C hides the count (3e53b L2)
ns '        if r.ident == "Command" {' '        if r.ident == "Command_never" {' a_name_that_hides_command_is_refused
# NS12 type C = Command hides the count
ns '            if ends_command(&t.ty) {' '            if ends_command(&t.ty) && t.ident == "never" {' a_name_that_hides_command_is_refused
# NS13 <Command>::new hides the count
ns '            if ends_command(&q.ty) {' '            if ends_command(&q.ty) && q.position > 9 {' a_name_that_hides_command_is_refused
# NS14 a rename inside a macro body hides the count
ns '                if after_as || in_angle {' '                if after_as && in_angle {' a_name_that_hides_command_is_refused
# NS15 a cfg(test) use … as C outside a test module is refused (test code needs no row)
ns '        if !is_cfg_test(&u.attrs) {' '        if !is_cfg_test(&[]) {' a_name_that_hides_command_is_refused
# NS16 a base that is not a commit is read anyway (3e53b L4)
ns '            &format!("{rev}^{{commit}}"),' '            &format!("{rev}^{{}}"),' a_base_without_the_list_is_none_and_a_bad_ref_is_an_error
# NS17 a base with the list is taken as one without (every get row through --bootstrap)
ns '    if have.trim().is_empty() {' '    if !have.trim().is_empty() {' a_base_without_the_list_is_none_and_a_bad_ref_is_an_error
# NS18 a type inside a macro body (Option<Command>) is refused as a rename (f163c r2 N3)
ns '                let in_angle = k > 0 && punct(k - 1, '"'"'<'"'"') && punct(i + 1, '"'"'>'"'"') && punct(i + 2, '"'"':'"'"');' '                let in_angle = k > 0 && punct(i + 1, '"'"'>'"'"');' a_name_that_hides_command_is_refused
# NS19 a path inside the angle brackets in a macro body is not seen (3e53b r3 N1)
ns '                while k >= 3' '                while k >= 300' a_name_that_hides_command_is_refused
