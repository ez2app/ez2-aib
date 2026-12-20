#!/usr/bin/env bash
# aib-knives: os=unix
# BL1–BL8 (18992 12-16; 9ad07 r41 ledger #9, Andy: the 第二大腦 picker had only 「先不指定」): the
# brains come from the library's own index (brk_ uids), each persona's 1.x brain is preselected
# only when the library has it (never another), a library brain opens and is bound, and the
# list says why it is short.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
lb() { python3 -I scripts/knife.py crates/aibd/src/registry.rs "$1" "$2" \
  --expect-fail "$3" -- cargo test -p aibd --locked --lib "registry::library_tests::$3"; }
e2e() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail library_brains_are_listed_preselected_by_the_1x_card_and_bound_at_open \
  -- cargo test -p aibd --locked --test brain_library library_brains_are_listed_preselected_by_the_1x_card_and_bound_at_open; }
# BL1 a library brain's uid not found (reason: brk_ uid refused at open)
lb '    let r = if uid.starts_with("brk_") {' '    let r = if uid.starts_with("brk_") && uid.is_empty() {' a_library_brains_uid_finds_its_route_key
# BL2 the 1.x brain never preselected (reason: 1x_not_preselected)
lb '        if usual.contains_key(who) {' '        if usual.contains_key(who) || !who.is_empty() {' a_1x_brain_the_library_lacks_preselects_nothing
# BL3 a 1.x brain the library lacks preselects another (reason: missing_route_preselected_another)
lb '            .find(|e| e.route_key.as_deref() == Some(route.as_str()))' '            .find(|e| e.route_key.as_deref() == Some(route.as_str()) || route.starts_with("core."))' a_1x_brain_the_library_lacks_preselects_nothing
# BL4 the fewest cards win (reason: not_most)
lb '            Some((_, bn, bat)) => (n, at) > (*bn, *bat),' '            Some((_, bn, bat)) => (n, at) < (*bn, *bat),' a_personas_1x_brain_is_what_most_of_its_cards_name
# BL5 an unset library said ok (reason: the page cannot say why)
lb '        Listing::File(_) | Listing::Library(_) => "ok",' '        Listing::File(_) | Listing::Library(_) => "unset",' the_list_says_why_it_is_short
# BL6 the preselection taken out of the lists (reason: persona_not_preselected)
e2e crates/aibd/src/registry.rs $'        let old = route_keys_1x(&home.join("identity").join("agents"));\n        with_1x(&mut usual, &r, &old);' $'        let old = route_keys_1x(&home.join("identity").join("agents"));\n        with_1x(&mut usual, &r, &old.into_iter().filter(|_| false).collect());'
# BL7 the binding taken out at open (reason: brain_not_bound)
e2e crates/aibd/src/seats.rs '            Ok(k) => Some(k),' '            Ok(k) => Some(k).filter(|k| k.is_empty()),'
# BL8 the library not listed (reason: library_not_listed)
e2e crates/aibd/src/registry.rs $'            let r = with_library(r, &l);\n            let u = usual_of(&data, &store);' $'            let r = with_library(r, &Listing::Unset("default_missing"));\n            let u = usual_of(&data, &store);'
