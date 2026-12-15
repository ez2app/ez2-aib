#!/usr/bin/env bash
# aib-knives: os=any
# PA1–PA16 (18992 12-15; DESIGN-usage-limit-relay §3, afb95 r1): a preview takes its parent's
# OAuth accounts only (no key, nothing of the parent's seats), keeps its own seats across
# restarts, opens the accounts in the parent's folders; the snapshot is read only as a plain
# file of this user, owner-only, of its version, naming a parent folder that is there; a preview
# on its parent's accounts adds, removes and logs out none.
# Not knifed here: the uid check (a file of another user needs a second user on the runner),
# hand_accounts / take_parent_accounts / from_parent (one process-wide OnceLock: set in a unit
# test it would refuse the other tests' acct_add).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
# the test names written out: the knife contract reads only $1..$9
snap() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_preview_gets_the_parents_oauth_accounts_only \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_preview_gets_the_parents_oauth_accounts_only; }
file() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_snapshot_is_read_only_as_the_parent_wrote_it \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_snapshot_is_read_only_as_the_parent_wrote_it; }
acts() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_preview_on_its_parents_accounts_adds_removes_and_logs_out_none \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_preview_on_its_parents_accounts_adds_removes_and_logs_out_none; }
# PA1 an API-key account handed on (reason: key_handed_on)
snap '        .filter(|a| a.method == "oauth" && id_ok(&a.id))' '        .filter(|a| (a.method == "oauth" || !a.method.is_empty()) && id_ok(&a.id))'
# PA2 the order keeps an account not handed on (reason: order_wrong)
snap '.filter(|i| kept(i)).cloned().collect()))' '.filter(|i| kept(i) || !i.is_empty()).cloned().collect()))'
# PA3 a key's limit handed on (reason: key_limit_handed_on)
snap $'        limits: b\n            .limits\n            .iter()\n            .filter(|(id, _)| kept(id))' $'        limits: b\n            .limits\n            .iter()\n            .filter(|(id, _)| kept(id) || !id.is_empty())'
# PA4 the parent's seats handed on (reason: parents_seats_handed_on)
snap '        first_labels: b.first_labels.clone(),' $'        first_labels: b.first_labels.clone(),\n        seats: b.seats.clone(),'
# PA5 the preview's own seats lost at a restart (reason: own_seats_lost)
snap '        seats: own.seats,' '        seats: own.seats.into_iter().filter(|_| false).collect(),'
# PA6 the file's book taken as it is (reason: taken_book_not_snapshot)
snap '        ..snapshot_of(parent)' '        ..parent.clone()'
# PA7 the account folders the preview's own (reason: folder_not_parents)
snap '    let at = parent.unwrap_or(home);' '    let at = parent.filter(|_| false).unwrap_or(home);'
# PA8 a file others may read taken (reason: open_file_read)
file '&& m.mode() & 0o777 == 0o600' '&& m.mode() & 0o700 == 0o600'
# PA9 a link followed (reason: link_read)
file '    let Ok(m) = std::fs::symlink_metadata(p) else {' '    let Ok(m) = std::fs::metadata(p) else {'
# PA10 another version read (reason: other_version_read)
file '    if v["v"] != 1 {' '    if v["v"] != 1 && v["v"] != 2 {'
# PA11 a parent folder that is not there taken (reason: missing_parent_read)
file '    (parent.is_absolute() && parent.is_dir()).then_some((' '    (parent.is_absolute() || parent.is_dir()).then_some(('
# PA12–PA14 the refusal skipped in add / remove / logout (reason: parents_folders_touched)
acts $'    if accounts_are_parents() {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some(req) = asked_add(&mut body) else {' $'    if accounts_are_parents() && false {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some(req) = asked_add(&mut body) else {'
acts $'    if accounts_are_parents() {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some((provider, id, ticket)) = asked_remove(&body) else {\n        return refuse(StatusCode::BAD_REQUEST, "bad_acct_remove");' $'    if accounts_are_parents() && false {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some((provider, id, ticket)) = asked_remove(&body) else {\n        return refuse(StatusCode::BAD_REQUEST, "bad_acct_remove");'
acts $'    if accounts_are_parents() {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some((provider, id, ticket)) = asked_remove(&body) else {\n        return refuse(StatusCode::BAD_REQUEST, "bad_acct_logout");' $'    if accounts_are_parents() && false {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some((provider, id, ticket)) = asked_remove(&body) else {\n        return refuse(StatusCode::BAD_REQUEST, "bad_acct_logout");'
# PA15 afb95 M1: a snapshot naming this very home taken (reason: own_snapshot_taken)
file '    if same_home(&parent, home) {' '    if same_home(&parent, home) && false {'
# PA16 the homes compared as written, a link to this home taken (reason: own_snapshot_taken)
file '        (Ok(x), Ok(y)) => x == y,' '        (Ok(_), Ok(_)) => a == b,'
echo "knives-preview-accounts: 全咬"
