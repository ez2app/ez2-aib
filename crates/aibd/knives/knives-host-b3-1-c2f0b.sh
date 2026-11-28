#!/usr/bin/env bash
# B3 slice 1「把主機交給一位夥伴管」read-only half (c2f0b 11-28; IFACE-host-handoff-c2f0b-1128,
# 3e53b PRE-READ-host-b2b4-3e53b-1128 Q3): managed_hosts table, the partner key made by the
# system's ssh-keygen, managed_host_list / managed_host_candidates.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
st() { python3 -I scripts/knife.py crates/aib-store/src/managed_test.rs "$1" "$2" \
  --expect-fail "managed_test::tests::$3" -- cargo test -p aib-store --locked --lib "managed_test::tests::$3"; }
mt() { python3 -I scripts/knife.py crates/aibd/src/managed_test.rs "$1" "$2" \
  --expect-fail "managed_test::tests::$3" -- cargo test -p aibd --locked --lib "managed_test::tests::$3"; }
mw() { python3 -I scripts/knife.py crates/aibd/src/managed_host_web.rs "$1" "$2" \
  --expect-fail "managed_host_web::tests::$3" -- cargo test -p aibd --locked --lib "managed_host_web::tests::$3"; }
# HB1 a second row with a name already handed over is added (bites a_managed_host_is_added_once_read_back_and_taken_away)
st '            if taken.is_some() {' '            if taken.is_some() && taken.is_none() {' \
  a_managed_host_is_added_once_read_back_and_taken_away
# HB2 a kind other than test / server is stored (bites a_managed_host_is_added_once_read_back_and_taken_away)
st "            kind TEXT NOT NULL CHECK (kind IN ('test', 'server'))," '            kind TEXT NOT NULL,' \
  a_managed_host_is_added_once_read_back_and_taken_away
# HB3 the partner pair is made again on every call (bites the_partner_key_is_made_once_and_only_a_private_file_is_used)
mt '    if std::fs::symlink_metadata(&key).is_err() {' '    if !key.as_os_str().is_empty() {' \
  the_partner_key_is_made_once_and_only_a_private_file_is_used
# HB4 a .pub left without its key is overwritten (bites the_partner_key_is_made_once_and_only_a_private_file_is_used)
mt '            return Err("partner_key_half");' '            let _ = "partner_key_half";' \
  the_partner_key_is_made_once_and_only_a_private_file_is_used
# HB5 a partner key others can read is used (bites the_partner_key_is_made_once_and_only_a_private_file_is_used)
mt '    if !partner_key_perms_ok(&key) {' '    if !partner_key_perms_ok(&key) && key.as_os_str().is_empty() {' \
  the_partner_key_is_made_once_and_only_a_private_file_is_used
# HB6 another key's .pub is read as the partner's (bites the_partner_key_is_made_once_and_only_a_private_file_is_used)
mt '        && comment == Some(PARTNER_TAG)' '        && comment.is_some()' \
  the_partner_key_is_made_once_and_only_a_private_file_is_used
# HB7 the candidates are under a key the page does not read (bites candidates_say_name_os_and_why_not_never_where)
mt '    serde_json::json!({ "hosts": items })' '    serde_json::json!({ "items": items })' \
  candidates_say_name_os_and_why_not_never_where
# HB8 the list tells the page the key file and the whole key (bites a_listed_host_says_where_and_its_fingerprint_not_its_key_file)
mw '        "kind": h.kind, "source": h.source,' '        "kind": h.kind, "source": h.source, "key_path": h.key_path, "hostkey": h.hostkey,' \
  a_listed_host_says_where_and_its_fingerprint_not_its_key_file
