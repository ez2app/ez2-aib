#!/usr/bin/env bash
# aib-knives: os=unix
# AV1–AV9 (18992 12-16; AV7–AV9 9ad07 12-16 a save approves, a turn-on with the SHA shown approves; Andy 「甲」 via 9ad07 q_432d8e82c678cca7, afb95 REVIEW-seat-plugins-09b3551323 M1):
# a person's skill changed since Andy approved it is given as the approved copy, one never
# approved is not given, the page's button (skill_accept) approves only the content it showed and
# is for the built-in page in this pairing only, the upgrade approves what is on then.
# os=unix: the copies' read-only modes are unix (Windows not_yet_windows_verified).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/seat_plugins.rs
G=crates/aibd/src/seat_input.rs
# the test names written out: the knife contract reads only $1..$9
ok_() { python3 -I scripts/knife.py crates/aibd/src/seat_plugins.rs "$1" "$2" \
  --expect-fail seat_plugins::tests::a_skill_changed_or_new_is_given_only_once_accepted \
  -- cargo test -p aibd --locked --lib seat_plugins::tests::a_skill_changed_or_new_is_given_only_once_accepted; }
# AV1 ① a skill changed since it was approved given as it is now (reason: changed_given_unapproved)
ok_ 'Some(a) if a.sha == now => {' 'Some(a) if a.sha == now || !a.sha.is_empty() => {'
# AV2 ② a skill never approved given without the button (reason: new_given_unapproved)
ok_ $'            None => {}\n        }\n    }\n    if first {' $'            None => {\n                out.insert(name, Source::Files(files));\n            }\n        }\n    }\n    if first {'
# AV4 ④ an accept of a content no longer there taken (reason: stale_sha_taken)
ok_ '    if now != sha {' '    if now != sha && sha.is_empty() {'
# AV5 the upgrade marks all new (reason: upgrade_not_approved)
ok_ '    let first = approved_book(root).is_none();' '    let first = approved_book(root).is_none() && false;'
# AV6 a page read before any start since the upgrade says new (reason: upgrade_said_new)
ok_ '    if approved_book(root).is_none() {' '    if approved_book(root).is_none() && false {'
# AV3 ③ a carried page or a user folder page presses the button (reason: gate_lost)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs '            if skills_from_user_page || page.carried {' '            if (skills_from_user_page || page.carried) && kind.as_deref() != Some(crate::skills_page::ACCEPT) {' \
  --expect-fail skills_page::tests::every_skills_act_is_for_the_built_in_page_in_this_pairing_only \
  -- cargo test -p aibd --locked --lib skills_page::tests::every_skills_act_is_for_the_built_in_page_in_this_pairing_only
# the save / turn-on test (9ad07 12-16)
sv_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail skills_page::tests::a_save_or_a_turn_on_with_its_sha_is_approved \
  -- cargo test -p aibd --locked --lib skills_page::tests::a_save_or_a_turn_on_with_its_sha_is_approved; }
S=crates/aibd/src/skills_page.rs
# AV7 saved from the page, still 「有新版」 (reason: saved_said_newer)
sv_ crates/aibd/src/skills_page.rs '            crate::seat_plugins::approve_saved(data, r, name);' '            let _ = (data, r, name);'
# AV8 turned on with another SHA, approved all the same (reason: wrong_sha_approved)
sv_ crates/aibd/src/skills_page.rs '                if crate::seat_plugins::accept(data, r, name, c).is_err() {' '                if crate::seat_plugins::accept(data, r, name, &crate::seat_plugins::tree_of(&crate::seat_plugins::read_tree(&r.source.join(name)).unwrap_or_default())).is_err() && !c.is_empty() {'
# AV9 a file the save did not show approved with it (reason: unseen_file_approved)
sv_ crates/aibd/src/seat_plugins.rs '        Some(old) => others(old) != others(&files),' '        Some(old) => others(old) != others(old),'
