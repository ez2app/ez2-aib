#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SU1-SU10 (001c4 12-10, DESIGN-gate-signed-ops r6 2, 12.3): what an owner signs about a person let in by ssh and about
# another computer is these lines with these values; stopping needs the key alone; the reason has no default.
# Each knife must turn its own test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py crates/aib-cloud-host/src/site_operation_people.rs "$1" "$2" --expect-fail "site_operation_people::tests::$3" \
        -- cargo test -p aib-cloud-host --locked --lib "site_operation_people::tests::$3"; }
# SU1 a name nobody can read is signed
k '            id_ok(self.user, "u-") && sshname::valid(self.name) && fingerprint_ok(self.fingerprint);' '            id_ok(self.user, "u-") && (sshname::valid(self.name) || true) && fingerprint_ok(self.fingerprint); // knife' a_value_that_is_not_one_is_not_signed
# SU2 any id is a person's
k '            id_ok(self.user, "u-") && sshname::valid(self.name) && fingerprint_ok(self.fingerprint);' '            !self.user.is_empty() && sshname::valid(self.name) && fingerprint_ok(self.fingerprint); // knife' a_value_that_is_not_one_is_not_signed
# SU3 an end that is no time
k '    until_secs(until)?;' '    let _ = until_secs(until); // knife' a_value_that_is_not_one_is_not_signed
# SU4 a name read back is shown as it is
k '    sshname::valid(&name).then_some(name)' '    (sshname::valid(&name) || true).then_some(name) // knife' the_lines_are_these_in_this_order
# SU5 stopping without a key
k '    fingerprint_ok(who.fingerprint).then_some(())?;' '    let _ = fingerprint_ok(who.fingerprint); // knife' somebody_not_known_can_be_stopped_by_the_key_alone
# SU6 a sixth person
k '    if !(1..=VOUCH_MAX).contains(&people.len()) {' '    if !(1..=VOUCH_MAX + 1).contains(&people.len()) { // knife' one_to_five_people_and_none_twice
# SU7 a person twice
k '        if twice {' '        if twice && false { // knife' one_to_five_people_and_none_twice
# SU8 any word is a computer
k '        && id_ok(c.id, "c-")' '        && !c.id.is_empty() // knife' a_computer_is_named_so_a_person_knows_it_and_the_reason_has_no_default
# SU9 an end no calendar has
k '        && end.as_deref() == Some(c.end);' '        && (end.as_deref() == Some(c.end) || true); // knife' a_computer_is_named_so_a_person_knows_it_and_the_reason_has_no_default
# SU10 the reason has a default
k '            _ => None,' '            _ => Some(Because::Replaced), // knife' a_computer_is_named_so_a_person_knows_it_and_the_reason_has_no_default
