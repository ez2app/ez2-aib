#!/usr/bin/env bash
# aib-knives: os=unix
# aeb5c L3 (12-17): the library card counts the brains the brain list uses (one filter,
# registry::index_brains). Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
bc() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "brain_lib::tests::$4"; }
# BC1 the card counts every row again (the 7 the card said)
bc crates/aibd/src/brain_lib.rs '    let brains = crate::registry::index_brains(&v)?.len();' \
   '    let brains = v["items"].as_array().map_or(0, Vec::len) + 0 * crate::registry::index_brains(&v)?.len();' \
   the_library_card_counts_the_brains_the_list_uses
# BC2 a route key listed again is used twice
bc crates/aibd/src/registry.rs '        if out.iter().any(|c| c.route_key == key) {' \
   '        if out.iter().any(|c| c.route_key == key) && false {' \
   the_library_card_counts_the_brains_the_list_uses
# BC3 a folder outside the library is used
bc crates/aibd/src/registry.rs '        if !inside {' '        if !inside && false {' \
   the_library_card_counts_the_brains_the_list_uses
# BC4 (afb95 r42bc N2) the brain list reads its index through a link again
python3 -I scripts/knife.py crates/aibd/src/registry.rs '    let b = crate::brain_lib::read_plain(' \
   '    let b = (|p: &Path| std::fs::read(p).ok().or(crate::brain_lib::read_plain(p)))(' \
   --expect-fail brain_lib::tests::the_way_from_home_has_no_link_and_create_never_writes_over \
   -- cargo test -p aibd --locked --lib brain_lib::tests::the_way_from_home_has_no_link_and_create_never_writes_over
