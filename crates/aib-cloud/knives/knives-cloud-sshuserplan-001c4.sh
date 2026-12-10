#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# UP1-UP23 (001c4 12-10, DESIGN-gate-signed-ops r8 12.1, 12.3, 12.4): what letting a person in by ssh, and for longer,
# changes in the roster, and when nothing is. Each knife must turn its own test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py crates/aib-cloud/src/sshuserplan.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-cloud --locked --lib "$3"; }
# UP1 an id of somebody gone is given again
k '        return Err(UserBad::IdTaken);' '        let _ = UserBad::IdTaken; // knife' sshuserplan::tests::nobody_is_let_in_twice_or_under_another_s_name
# UP2 any text is a name
k '    if !sshname::valid(who.name) {' '    if !sshname::valid(who.name) && false { // knife' sshuserplan::tests::nobody_is_let_in_twice_or_under_another_s_name
# UP3 a name that reads like another's
k '        name.is_some_and(|n| sshname::alike(n, who.name))' '        name.is_some_and(|n| n == who.name || (false && sshname::alike(n, who.name))) // knife' sshuserplan::tests::nobody_is_let_in_twice_or_under_another_s_name
# UP4 a name of somebody gone stays taken
k '    if people.iter().any(|(_, m, raw)| !gone(m, raw) && alike(raw)) {' '    if people.iter().any(|(_, m, raw)| (!gone(m, raw) || true) && alike(raw)) { // knife' sshuserplan::tests::nobody_is_let_in_twice_or_under_another_s_name
# UP5 a key that was revoked comes back
k '    if keys.any(|k| k.public_key == key.line) {' '    if keys.any(|k| k.public_key == key.line && !k.revoked) { // knife' sshuserplan::tests::nobody_is_let_in_twice_or_under_another_s_name
# UP6 a fourth person
k 'pub const MAX_PER_SITE: usize = 3;' 'pub const MAX_PER_SITE: usize = 4; // knife' sshuserplan::tests::a_site_lets_three_people_in_at_a_time
# UP7 who ended keeps a place for ever
k '        keys.any(|k| k.sites.iter().any(|s| s == site) && k.expires.as_deref() > Some(now))' '        keys.any(|k| k.sites.iter().any(|s| s == site) && (k.expires.as_deref() > Some(now) || true)) // knife' sshuserplan::tests::a_site_lets_three_people_in_at_a_time
# UP8 the people of another site are counted
k '        keys.any(|k| k.sites.iter().any(|s| s == site) && k.expires.as_deref() > Some(now))' '        keys.any(|k| k.sites.iter().any(|s| s == site || true) && k.expires.as_deref() > Some(now)) // knife' sshuserplan::tests::a_site_lets_three_people_in_at_a_time
# UP9 a held person's place is given away
k '    let live = people.iter().filter(|(_, m, raw)| !gone(m, raw) && here(m));' '    let live = people.iter().filter(|(_, m, raw)| !gone(m, raw) && !m.held && here(m)); // knife' sshuserplan::tests::a_site_lets_three_people_in_at_a_time
# UP10 an end that is past
k '        .filter(|u| u % 60 == 0 && utc_stamp(*u) == who.until && *u > now)' '        .filter(|u| u % 60 == 0 && utc_stamp(*u) == who.until && (*u > now || true)) // knife' sshuserplan::tests::an_end_is_after_now_and_within_ninety_days
# UP11 an end sshd would round
k '        .filter(|u| u % 60 == 0 && utc_stamp(*u) == who.until && *u > now)' '        .filter(|u| utc_stamp(*u) == who.until && *u > now) // knife' sshuserplan::tests::an_end_is_after_now_and_within_ninety_days
# UP12 more than ninety days
k '    if until > now + MAX_SECS {' '    if until > now + MAX_SECS + 60 { // knife' sshuserplan::tests::an_end_is_after_now_and_within_ninety_days
# UP13 "longer" makes it shorter
k '    if who.until <= was {' '    if who.until <= was && false { // knife' sshuserplan::tests::an_end_is_after_now_and_within_ninety_days
# UP14 the name the owner read is not looked at
k '            && text(raw, "name").as_deref() == Some(who.name)' '            && (text(raw, "name").as_deref() == Some(who.name) || true) // knife' sshuserplan::tests::longer_is_for_exactly_the_person_who_was_signed
# UP15 nor the key
k '            && fp.as_deref() == Some(who.fingerprint)' '            && (fp.as_deref() == Some(who.fingerprint) || true) // knife' sshuserplan::tests::longer_is_for_exactly_the_person_who_was_signed
# UP16 nor the site
k '            && m.keys.iter().all(|k| k.sites == [who.site])' '            && m.keys.iter().all(|k| k.sites == [who.site] || true) // knife' sshuserplan::tests::longer_is_for_exactly_the_person_who_was_signed
# UP17 somebody out for good comes back
k '    let found = people.iter().find(|(_, m, raw)| same(m, raw) && !gone(m, raw));' '    let found = people.iter().find(|(_, m, raw)| same(m, raw) && (!gone(m, raw) || true)); // knife' sshuserplan::tests::longer_is_for_exactly_the_person_who_was_signed
# UP18 a held or paused person is let in for longer
k '    if m.held || m.paused {' '    if (m.held || m.paused) && false { // knife' sshuserplan::tests::longer_is_for_exactly_the_person_who_was_signed
# UP19 the old sponsor goes on answering
k '    member.insert("sponsor".into(), json!(who.sponsor));' '    let _ = member.insert("sponsor".into(), json!(before)); // knife' sshuserplan::tests::longer_is_for_exactly_the_person_who_was_signed
# UP20 who comes back after their end takes a fourth place
k '    if was <= who.now && at_site(&people, who.site, who.now) >= MAX_PER_SITE {' '    if was <= who.now && at_site(&people, who.site, who.now) > MAX_PER_SITE { // knife' sshuserplan::tests::who_comes_back_after_their_end_needs_a_place
# UP21 a roster too long to be read
k '    if text.len() >= who.roster_max {' '    if text.len() > who.roster_max { // knife' sshuserplan::tests::a_roster_nobody_could_read_is_not_written
# UP22 another tenant's roster
k '    if read.tenant_id != who.tenant {' '    if read.tenant_id != who.tenant && false { // knife' sshuserplan::tests::a_roster_nobody_could_read_is_not_written
# UP23 keys not migrated are left out of what is written
k '    if roster::unmigrated_ssh_keys(&read) > 0 {' '    if roster::unmigrated_ssh_keys(&read) > 99 { // knife' sshuserplan::tests::a_roster_nobody_could_read_is_not_written
