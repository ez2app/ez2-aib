#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# EN1-EN6 (9ad07 12-11, DESIGN-card-revoke r4 3d): the stopped list has `entry <tenant>/SHA256:<key>` lines, a
# customer's key at the entry, found only as itself and at its tenant, written in the half every stop has. Each knife
# must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
t() { python3 -I scripts/knife.py crates/aib-cloud-host/src/stoplist.rs "$1" "$2" \
        --expect-fail "stoplist::tests::$3" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "stoplist::tests::$3"; }
# EN1 the word `entry` is not known: the whole list is not read
t '            "entry" => Kind::Entry,' '            "entry-" => Kind::Entry, // knife' what_is_added_is_found_as_itself_only
# EN2 an entry key is looked for among ssh keys
t '        self.has(Kind::Entry, &format!("{tenant}/{fp}"))' \
  '        self.has(Kind::SshKey, &format!("{tenant}/{fp}")) // knife' what_is_added_is_found_as_itself_only
# EN3 an entry key is stopped at every tenant
t '        self.has(Kind::Entry, &format!("{tenant}/{fp}"))' \
  '        self.rows.iter().any(|r| r.kind == Kind::Entry && r.value.ends_with(&format!("/{fp}"))) // knife' \
  what_is_added_is_found_as_itself_only
# EN4 an entry line without its tenant is written
t "            Kind::SshKey | Kind::Entry => value" \
  "            Kind::Entry => value.split_once('/').is_none_or(|(t, k)| valid_code(t) && fp_ok(k)), Kind::SshKey => value // knife" \
  all_of_them_or_none
# EN5 entry lines are counted in the ssh keys' half
t '    let adds_ssh_key = new.iter().any(|w| w.0 == Kind::SshKey);' \
  '    let adds_ssh_key = new.iter().any(|w| matches!(w.0, Kind::SshKey | Kind::Entry)); // knife' \
  ssh_keys_never_take_the_room_of_a_stop
# EN6 an entry key is an ssh key
t '        self.has(Kind::SshKey, &format!("{tenant}/{fp}"))' \
  '        self.has(Kind::SshKey, &format!("{tenant}/{fp}")) || self.has(Kind::Entry, &format!("{tenant}/{fp}")) // knife' \
  what_is_added_is_found_as_itself_only
