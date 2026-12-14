#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# SR1-SR17 (001c4 12-10, DESIGN-gate-signed-ops r8 12.1, 12.5): the role `ssh` may do none of the table's operations
# and is no role of an entry; such a member is exactly one person, one site, one key with an end, a fingerprint and a
# sponsor, and nobody else has any of it; their key has its lines, and none while they are held or paused.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud --locked --lib "$4"; }
# SR1 an ssh user reads a site's status
k customer.rs '                matches!(self, Owner | Admin | Editor | Publisher | Analyst | Viewer)' \
  '                matches!(self, Owner | Admin | Editor | Publisher | Analyst | Viewer | Role::Ssh) // knife' customer::tests::a_role_gives_what_the_table_says_and_no_more
# SR2 an entry takes the role
k customer.rs '        let role = Role::parse(part).filter(|r| *r != Role::Ssh)?;' \
  '        let role = Role::parse(part).filter(|r| *r != Role::Ssh || part.len() == 3)?; // knife' customer::tests::a_role_gives_what_the_table_says_and_no_more
# SR3 who is held has lines
k roster.rs '    !m.held && !m.paused && (administers(m, site) || ssh_user)' \
  '    (!m.held || ssh_user) && !m.paused && (administers(m, site) || ssh_user) // knife' roster::tests::an_ssh_user_gets_lines_for_the_one_site_unless_held
# SR17 who is paused has lines
k roster.rs '    !m.held && !m.paused && (administers(m, site) || ssh_user)' \
  '    !m.held && (!m.paused || ssh_user) && (administers(m, site) || ssh_user) // knife' roster::tests::an_ssh_user_gets_lines_for_the_one_site_unless_held
# SR4 an ssh user has no lines
k roster.rs '    let ssh_user = m.roles.contains(&Role::Ssh) && reaches(m, site);' \
  '    let ssh_user = m.roles.contains(&Role::Ssh) && reaches(m, site) && false; // knife' roster::tests::an_ssh_user_gets_lines_for_the_one_site_unless_held
# SR5 a second role beside it
k roster.rs '    let ([_], Scope::Sites(sites), [key]) = (roles, scope, keys) else {' \
  '    let ([_, ..], Scope::Sites(sites), [key]) = (roles, scope, keys) else { // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR6 a second key
k roster.rs '    let ([_], Scope::Sites(sites), [key]) = (roles, scope, keys) else {' \
  '    let ([_], Scope::Sites(sites), [key, ..]) = (roles, scope, keys) else { // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR7 a second site
k roster.rs '        && sites.len() == 1' '        && !sites.is_empty() // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR8 a key without an end
k roster.rs '        && key.expires.is_some()' '        && (key.expires.is_some() || true) // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR9 a key nothing can name to remove it
k roster.rs '        && named;' '        && (named || true); // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR10 any id that starts as theirs
k roster.rs '    let whole = is_id(id, "u-")' '    let whole = (is_id(id, "u-") || id.starts_with("u-")) // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR11 anything for a sponsor
k roster.rs '    let sponsor = m.get("sponsor")?.as_str().filter(|s| is_id(s, "c-"))?;' \
  '    let sponsor = m.get("sponsor")?.as_str().filter(|s| is_id(s, "c-") || !s.is_empty())?; // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR12 another member with an id of theirs
k roster.rs '        let plain = !id.starts_with("u-") && !theirs.iter().any(|k| m.contains_key(*k));' \
  '        let plain = !id.is_empty() && !theirs.iter().any(|k| m.contains_key(*k)); // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR13 another member with a sponsor
k roster.rs '        let theirs = ["sponsor", "held", "paused"];' '        let theirs = ["held", "paused"]; // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR14 another member held: taken, and not held
k roster.rs '        let theirs = ["sponsor", "held", "paused"];' '        let theirs = ["sponsor", "paused"]; // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR16 another member paused: taken, and not paused
k roster.rs '        let theirs = ["sponsor", "held", "paused"];' '        let theirs = ["sponsor", "held"]; // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
# SR15 a key without its site
k roster.rs '        && key.sites == *sites' '        && (key.sites == *sites || key.sites.is_empty()) // knife' roster::tests::an_ssh_user_that_is_not_whole_refuses_the_roster
