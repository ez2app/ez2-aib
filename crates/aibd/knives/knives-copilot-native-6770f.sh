#!/usr/bin/env bash
# aib-knives: os=unix   # the tests make links and fake executables (cfg(unix))
# CN1–CN16 (6770f 11-28; CN16 the keychain asked in the seat HOME, ebab8 n=56; CN8 the Windows leaf O; CN9 copilot not counted on Windows; CN10 CN11 node's names dropped, 3e53b N6; CN12 CN13 native first and npm's entry tail, f163c r4 N3; CN14 CN15 the policy's writing checks now, 3e53b r7 L1; f163c NARROW-copilot-install-ways andywin + this Mac's codesign; 3e53b REVIEW-copilotnode r4 N1):
# copilot by any of its maker's ways is a native file: npm's install runs its platform package's GitHub-signed native file
# (Team ID VEKTX9H2N7), found from npm's entry in npm's global folder, its real path inside the entry's @github, checked as
# any native's; refused, nothing else is taken; node never runs copilot. Each rule broken turns its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '            let inside = std::fs::canonicalize(&exe).is_ok_and(|r| r.starts_with(github));' \
  '            let inside = std::fs::canonicalize(&exe).is_ok_and(|r| r.starts_with(github) || !r.as_os_str().is_empty()); // knife' \
  --expect-fail session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '    if packaged.kind != LookKind::NotFound {' \
  '    if packaged.kind == LookKind::Native { // knife' \
  --expect-fail session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '    let package = format!("{name}-{os}-{arch}");' \
  '    let package = format!("{name}-{arch}-{os}"); // knife' \
  --expect-fail session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '            std::fs::canonicalize(r).is_ok_and(|r| real.starts_with(&r) && real != r.as_path())' \
  '            std::fs::canonicalize(r).is_ok_and(|r| real.starts_with(&r) || real != r.as_path()) // knife' \
  --expect-fail session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '            COPILOT_ENTRY.iter().fold(d.clone(), |p, part| p.join(part))' \
  '            COPILOT_ENTRY.iter().fold(d.join("x"), |p, part| p.join(part)) // knife' \
  --expect-fail session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '            github.join(&package),' \
  '            github.join(&package).join("x"), // knife' \
  --expect-fail session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::npm_s_copilot_runs_its_own_signed_native_file_not_node
python3 -I scripts/knife.py crates/aibd/src/provider_fetch/maker.rs \
  '    ("copilot", "VEKTX9H2N7"),' \
  '    ("copilot", "5Y6N3AJ54S"), // knife' \
  --expect-fail provider_fetch::maker::tests::a_policy_program_has_its_makers_team_id \
  -- cargo test -p aibd --locked --lib provider_fetch::maker::tests::a_policy_program_has_its_makers_team_id
python3 -I scripts/knife.py crates/aibd/src/provider_fetch/maker.rs \
  'pub const POLICY_ORGS: [(&str, &str); 1] = [("copilot", "GitHub, Inc.")];' \
  'pub const POLICY_ORGS: [(&str, &str); 1] = [("copilot", "X Corp.")]; // knife' \
  --expect-fail provider_fetch::maker::tests::a_policy_program_has_its_makers_team_id \
  -- cargo test -p aibd --locked --lib provider_fetch::maker::tests::a_policy_program_has_its_makers_team_id
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '    !(windows && (name == COPILOT || name == "agy"))' \
  '    !(windows && name == "none") // knife' \
  --expect-fail session_policy_setup::tests::copilot_does_not_open_on_windows_yet \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::copilot_does_not_open_on_windows_yet
# CN10 a copilot seat keeps node's names from its request or policy
python3 -I scripts/knife.py crates/aibd/src/sessions.rs \
  '            || crate::copilot_wire::node_env(k)' \
  '            || crate::copilot_wire::node_env("none") // knife' \
  --expect-fail sessions::tests::a_copilot_seat_gets_no_node_names \
  -- cargo test -p aibd --locked --lib sessions::tests::a_copilot_seat_gets_no_node_names
# CN11 a copilot login keeps node's names
python3 -I scripts/knife.py crates/aibd/src/copilot_wire.rs \
  '        !k.eq_ignore_ascii_case(PIN_UPDATE.0) && !k.eq_ignore_ascii_case(PIN_DIST) && !node_env(&k)' \
  '        !k.eq_ignore_ascii_case(PIN_UPDATE.0) && !k.eq_ignore_ascii_case(PIN_DIST) && !node_env("none") // knife' \
  --expect-fail copilot_wire::tests::node_names_go_from_copilot_without_refusing_it \
  -- cargo test -p aibd --locked --lib copilot_wire::tests::node_names_go_from_copilot_without_refusing_it
# CN12 npm's copilot taken before a native one found
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '    if native.kind == LookKind::Native {' \
  '    if native.kind == LookKind::Native && places.npm.is_empty() { // knife' \
  --expect-fail session_policy_setup::tests::a_native_copilot_is_found_before_the_npm_one \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::a_native_copilot_is_found_before_the_npm_one
# CN13 another .js beside npm's entry taken as the entry
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '        && tail.iter().rev().zip(COPILOT_ENTRY).all(|(a, b)| a == b);' \
  '        && tail.iter().rev().zip(COPILOT_ENTRY).all(|(a, b)| a == b || b.ends_with(".js")); // knife' \
  --expect-fail session_policy_setup::tests::npm_s_entry_is_its_whole_tail_inside_npm_s_folder \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::npm_s_entry_is_its_whole_tail_inside_npm_s_folder
# CN14 the policy's writing takes a kept yes
python3 -I scripts/knife.py crates/aibd/src/provider_fetch/maker.rs \
  '        Some(before) => kept_check(what, who, path, before, &stamp, now, check),' \
  '        Some(before) => cached_answer(what, who, path, &before, now).unwrap_or_else(|| kept_check(what, who, path, before.clone(), &stamp, now, check)), // knife' \
  --expect-fail provider_fetch::maker::tests::a_check_made_now_takes_nothing_kept_and_keeps_its_answer \
  -- cargo test -p aibd --locked --lib provider_fetch::maker::tests::a_check_made_now_takes_nothing_kept_and_keeps_its_answer
# CN15 the policy's looks not made with every check now
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '    let _back = Back(WRITING.with(|w| w.replace(true)));' \
  '    let _back = Back(WRITING.with(|w| w.replace(false))); // knife' \
  --expect-fail session_policy_setup::tests::the_policy_s_looks_are_checked_now_and_only_inside \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::the_policy_s_looks_are_checked_now_and_only_inside
# CN16 copilot's keychain asked in this aibd's own HOME (a preview's is its folder's: not logged in; ebab8 20:05 n=56)
python3 -I scripts/knife.py crates/aibd/src/workspace.rs \
  '    if let Some(h) = home {' \
  '    if let Some(h) = home.filter(|_| false) { // knife' \
  --expect-fail workspace::tests::a_brand_without_a_login_under_the_seat_home_is_not_logged_in \
  -- cargo test -p aibd --locked --lib workspace::tests::a_brand_without_a_login_under_the_seat_home_is_not_logged_in
