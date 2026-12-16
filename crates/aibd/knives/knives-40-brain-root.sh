#!/usr/bin/env bash
# aib-knives: os=unix
# BR1–BR14 (7b81e 11-20, c12; 18992 12-16 r41 for Andy 12-16 23:3x「改預設成 ~/Ez2/Vault」, which
# replaces 11-19's「不寫死」, 9ad07 q_8cf9226d4c11615a; afb95 q_6720c2a3765f85ed (a) and
# REVIEW-r41-plans B2 / B3): the library is <home>/Ez2/Vault under this aibd's own HOME (the
# owner's setting, reserved, first); no environment variable, no vault-dir line and not the seat
# home decide it; the root is a real folder, not a link; the list comes from the library's own
# index, a brain outside the library or two sharing a uid are left out. Each, broken, turns its
# own test red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rf() { python3 -I scripts/knife.py crates/aibd/src/registry.rs "$1" "$2" --expect-fail "registry::tests::the_brain_library_is_the_default_under_home_and_nothing_else_decides" \
  -- cargo test -p aibd --locked --lib "registry::tests::the_brain_library_is_the_default_under_home_and_nothing_else_decides"; }
rl() { python3 -I scripts/knife.py crates/aibd/src/registry.rs "$1" "$2" --expect-fail "registry::tests::the_library_lists_active_routed_folders_and_never_shows_a_key" \
  -- cargo test -p aibd --locked --lib "registry::tests::the_library_lists_active_routed_folders_and_never_shows_a_key"; }
rc() { python3 -I scripts/knife.py crates/aibd/src/registry.rs "$1" "$2" --expect-fail "registry::library_tests::two_library_brains_sharing_a_uid_are_both_left_out" \
  -- cargo test -p aibd --locked --lib "registry::library_tests::two_library_brains_sharing_a_uid_are_both_left_out"; }
# BR1 an environment variable decides the library (red on another_place_read)
rf '        Some(Ok(p)) => ("owner_set", p),' \
   $'        Some(Ok(p)) => ("owner_set", p),\n        None if lookup("AIBD_BRAIN_ROOT").is_some() => ("env", PathBuf::from(lookup("AIBD_BRAIN_ROOT").unwrap_or_default())),'
# BR2 the seat home (not this aibd's own) decides it (red on another_place_read)
rf '            let Some(home) = lookup("HOME")' \
   '            let Some(home) = lookup("AIBD_SEAT_HOME").or_else(|| lookup("HOME"))'
# BR3 a link as the root is followed (red on root_link_followed)
rf '    let m = match std::fs::symlink_metadata(p) {' \
   '    let m = match std::fs::metadata(p) {'
# BR4 a file as the root is taken (red on file_root_taken)
rf '    if !m.is_dir() {' \
   '    if !m.is_dir() && !m.is_file() {'
# BR5 the default place is not where it is looked for (red on default_not_read)
rf '            ("default", p)' \
   '            ("default", p.join("none"))'
# BR6 the default not there does not say default_missing (red on another_place_read)
rf '        Err("root_missing") if from == "default" => BrainRoot::Unusable("default_missing"),' \
   '        Err("root_missing") if from.is_empty() => BrainRoot::Unusable("default_missing"),'
# BR7 archived folders are listed
rl '        if i.get("status").and_then(Value::as_str) != Some("active") {' \
   '        if false { // knife'
# BR8 a route key listed twice shows twice
rl '        if out.iter().any(|c| c.route_key == key) {' \
   '        if false { // knife'
# BR9 no library reads as the demo
rl '    let mut b = candidates_body(Some(l.list()));' \
   '    let mut b = candidates_body(Some(l.list()).filter(|v| !v.is_empty())); // knife'
# BR10 a library with no index reads as an empty list, not index_unreadable
rl '            index_candidates(&root).map_or(Listing::IndexUnreadable, Listing::Library)' \
   '            index_candidates(&root).map_or(Listing::Library(Vec::new()), Listing::Library) // knife'
# BR11 a brain whose folder is outside the library is listed (red on outside_listed)
rl '            .is_some_and(aib_store::brain_notes::rel_path_ok);' \
   '            .is_some_and(|p| aib_store::brain_notes::rel_path_ok(p) || !p.is_empty());'
# BR12 two brains sharing a uid are listed (red on clash_listed)
rc '            || clash.contains(&library_uid(&c.route_key))' \
   '            || (clash.contains(&library_uid(&c.route_key)) && clash.is_empty())'
# BR13 every uid counts as a clash (red on no_clash_flagged)
rc '        .filter(|(_, n)| *n > 1)' \
   '        .filter(|(_, n)| *n > 0)'
# BR14 (afb95 REVIEW-r41-code M1) the library's root made a link is written through (red on root_link_followed)
python3 -I scripts/knife.py crates/aibd/src/brain_note.rs \
  '        let flags = OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_RDONLY | OFlag::O_CLOEXEC;' \
  '        let flags = OFlag::O_DIRECTORY | OFlag::O_RDONLY | OFlag::O_CLOEXEC;' \
  --expect-fail brain_note::tests::the_library_root_made_a_link_is_not_written_through \
  -- cargo test -p aibd --locked --lib brain_note::tests::the_library_root_made_a_link_is_not_written_through
