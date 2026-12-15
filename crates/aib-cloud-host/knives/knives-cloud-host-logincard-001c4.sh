#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# LC1-LC19 (001c4 12-12, SPEC-site-login-card-39ac5-1211 r8 §二.2, §七): the host half of the login
# card. A login link names its login, of a WordPress login's shape, signed after the hash; the old
# form of three words is no plan; root's worker hands a signed login link to the login's own code,
# which keeps the plan's hash on standard input; `login-admins` lists only who can manage_options,
# for the card's owner only; the plugin's audit line has no token and no hash. Each knife must turn
# its own test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
kl() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --lib "$4"; }
# ---- the signed bytes
# LC1 the login is not in the signed bytes
kl site_operation_proof.rs '            params = format!("{of_lines}token_sha256 {token_sha256}\nlogin {login}\n");' \
  '            params = format!("{of_lines}token_sha256 {token_sha256}\n{}", &login[..0]); // knife' \
  site_operation_proof::tests::login_link_payload_is_the_pinned_vector
# LC2 a login of any shape is signed
kl site_operation_proof.rs '        } if lower_hex(token_sha256, 64) && login_ok(login) => {' \
  '        } if lower_hex(token_sha256, 64) && (login_ok(login) || !login.is_empty()) => { // knife' \
  site_operation_proof::tests::login_link_fields_outside_their_shapes_are_refused
# LC3 a login of 61 is taken
kl site_operation_proof.rs '    (1..=60).contains(&login.len())' '    (1..=61).contains(&login.len()) // knife' \
  site_operation_proof::tests::login_link_fields_outside_their_shapes_are_refused
# ---- the gate's plan
# LC4 the gate does not look at the login's shape itself
k signedplan.rs '            if !proof::login_ok(login) {' '            if !proof::login_ok(login) && login.is_empty() { // knife' \
  signedrun::tests::a_login_link_is_four_words_and_a_login_of_its_shape
# LC5 the old form of three words is a plan
k signedplan.rs '        [LOGIN, code, sha256, login] => {' \
  '        [LOGIN, code, sha256, ref more @ ..] if more.len() <= 1 => { let login = more.first().copied().unwrap_or("ops"); // knife' \
  signedrun::tests::a_login_link_is_four_words_and_a_login_of_its_shape
# LC6 the login line before the hash
k signedplan.rs '        LOGIN => &["member", "domain", "token_sha256", "login"],' \
  '        LOGIN => &["member", "domain", "login", "token_sha256"], // knife' \
  signedrun::tests::the_answers_have_the_lines_of_the_shared_fixtures
# LC7 the card lets the old form of three words through
k cardcall.rs '        | ["site-plan", signedplan::LOGIN, c, _, _] => Some(Asked {' \
  '        | ["site-plan", signedplan::LOGIN, c, _, ..] => Some(Asked { // knife' \
  cardcall::tests::what_is_not_on_the_list_is_refused
# ---- root's worker
# LC8 a signed login link falls to the people's hand ("unavailable") again
k site_operation_worker.rs '        p::LOGIN => Hand::Login,' '        p::LOGIN if action.is_empty() => Hand::Login, // knife' \
  signedrun::tests::each_action_has_its_own_hand_on_the_host
# LC9 the plan's hash goes into an argument list
k loginlink.rs '        .run_input(&wp(spec, &["eval", &program]), token_sha256.as_bytes())' \
  '        .run_input(&wp(spec, &["eval", &program, token_sha256]), token_sha256.as_bytes()) // knife' \
  loginlink::tests::a_signed_login_keeps_the_plans_hash_on_standard_input
# LC10 the plan's site is not the one whose first name the domain is
k loginlink.rs '            if spec.code != site {' '            if spec.code != site && site.is_empty() { // knife' \
  loginlink::tests::a_signed_login_is_journaled_without_the_hash
# LC11 the status passes expires_at of any result
k site_operation_dispatch.rs '                    ["expires_at", v] if login => {' \
  '                    ["expires_at", v] if login || !v.is_empty() => { // knife' \
  site_operation_dispatch::tests::expires_at_passes_for_a_login_link_result_only
# ---- login-admins
# LC12 a user who cannot manage_options is listed
k loginlink.rs '        if !admin || !proof::login_ok(login) || list' \
  '        if (!admin && login.is_empty()) || !proof::login_ok(login) || list' \
  loginlink::tests::the_admins_listed_are_those_who_manage_options_only
# LC13 the site is not asked for the capability
k loginlink.rs "'capability' => 'manage_options', 'number' => {n}," "'number' => {n}, /* knife */" \
  loginlink::tests::the_admins_are_read_as_the_site_without_writing
# LC14 a direction mark stays in a name
k loginlink.rs '        .filter(|c| !hidden_char(*c))' \
  "        .filter(|c| !hidden_char(*c) || *c == '\\u{202E}') // knife" \
  loginlink::tests::the_admins_listed_are_those_who_manage_options_only
# LC15 more than fifty are listed
k loginlink.rs '        if !admin || !proof::login_ok(login) || list.len() == ADMINS_MAX {' \
  '        if !admin || !proof::login_ok(login) || list.len() == ADMINS_MAX + 1 { // knife' \
  loginlink::tests::the_admins_listed_are_those_who_manage_options_only
# LC16 a card that is not the owner's lists the administrators
k cardcall.rs '            if ask == Ask::LoginAdmins {' '            if ask == Ask::LoginAdmins && false { // knife' \
  cardcall::tests::only_an_owner_lists_the_administrators
# ---- the plugin (N3)
# LC17 the audit line carries the key, the token's hash
k ez2-onetime-login.php "' outcome=' . \$how);" "' outcome=' . \$how . ' key=' . \$key);" \
  loginlink::tests::the_mu_plugin_writes_one_audit_line_without_the_token
# LC18 our plugin before its audit line is taken for another one and never replaced
k loginlink.rs '        Some(sha) if sha == MU_PLUGIN_SHA256_BEFORE => Ok(MuState::Older),' \
  '        Some(sha) if sha == MU_PLUGIN_SHA256_BEFORE && sha.is_empty() => Ok(MuState::Older), // knife' \
  loginlink::tests::an_older_reviewed_plugin_is_replaced
# LC19 (aeb5c L1) fifty-one rows with one left out are taken for the whole site: cut only past fifty admins
k loginlink.rs '        cut: rows > ADMINS_MAX,' \
  '        cut: rows > ADMINS_MAX && said.lines().filter(|l| l.starts_with("admin\t") && l.split("\t").nth(1).is_some_and(proof::login_ok)).count() > ADMINS_MAX, // knife' \
  loginlink::tests::fifty_one_rows_are_a_cut_list_whatever_is_left_out
echo "knives-cloud-host-logincard-001c4: 19 bit"
