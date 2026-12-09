#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# SP1-SP10 (18992 12-10, customer ssh P2a-2, P2a-0 r1 §3 / r2 §B): what sshd -T prints for a jump account and for
# the host is read key by key (missing, doubled or another value differs; never "the first one counts"); the expected
# settings are the jump block's own; only OpenSSH 9.1 or later, named exactly once, takes an expiry-time ending in Z.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sp() { python3 -I scripts/knife.py crates/aib-cloud/src/sshkey.rs "$1" "$2" --expect-fail "sshkey::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "sshkey::tests::$3"; }
# SP1 another value passes
sp '            [one] if *one == want => continue,' \
   '            [one] if *one == want || !one.is_empty() => continue, // knife' \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP2 a doubled key counts by its first value
sp '            many => Some(many.join(" | ")),' \
   '            [first, ..] if *first == want => continue, many => Some(many.join(" | ")), // knife' \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP3 a missing key passes
sp '            [] => None,' \
   '            [] => continue, // knife' \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP4 a key printed in another case is another key
sp '            if k.eq_ignore_ascii_case(key) {' \
   '            if k == key { // knife' \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP5 a trailing blank is part of the value
sp "            let line = line.trim_end_matches([' ', '\\t']);" \
   "            let line = line.trim_end_matches(['\\t']); // knife" \
   sshd_t_differs_on_a_missing_doubled_or_wrong_setting
# SP6 OpenSSH 9.0 takes an expiry ending in Z
sp '    (major, minor) >= (9, 1)' \
   '    (major, minor) >= (9, 0) // knife' \
   only_openssh_9_1_or_later_takes_an_expiry_ending_in_z
# SP7 of two versions in one text the first counts
sp '    let (Some((at, _)), None) = (found.next(), found.next()) else {' \
   '    let (Some((at, _)), _) = (found.next(), found.next()) else { // knife' \
   only_openssh_9_1_or_later_takes_an_expiry_ending_in_z
# SP8 a version number of four digits is read
sp '        if n == 0 || n > 3 {' \
   '        if n == 0 || n > 4 { // knife' \
   only_openssh_9_1_or_later_takes_an_expiry_ending_in_z
# SP9 the expected settings drift from the jump block
sp '        ("permitlisten", "none"),' \
   '        ("permitlisten", "any"), // knife' \
   the_jump_expectation_is_the_dropin_word_for_word
# SP10 the host is not checked for a user CA
sp 'pub const GLOBAL_EXPECT: &[(&str, &str)] = &[("trustedusercakeys", "none")];' \
   'pub const GLOBAL_EXPECT: &[(&str, &str)] = &[]; // knife' \
   the_jump_expectation_is_the_dropin_word_for_word
# SL1-SL11 (18992 12-10, P2a-0 r1 §3 / r2 §A §E): a key's end is on the minute, after now and within a year, from
# exactly one of --days / --until; remove writes the one key revoked, asked by a member the roster says may.
pl() { python3 -I scripts/knife.py crates/aib-cloud/src/sshkeyplan.rs "$1" "$2" --expect-fail "sshkeyplan::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "sshkeyplan::tests::$3"; }
# SL1 zero days is a day count
pl '            if !(1..=MAX_DAYS).contains(&d) {' \
   '            if !(0..=MAX_DAYS).contains(&d) { // knife' \
   a_keys_end_is_on_the_minute_and_within_a_year
# SL2 the end from --days keeps its seconds
pl '            (now + u64::from(d) * DAY_SECS) / 60 * 60' \
   '            (now + u64::from(d) * DAY_SECS) / 60 * 60 + now % 60 // knife' \
   a_keys_end_is_on_the_minute_and_within_a_year
# SL3 an --until of now is taken
pl '            if end <= now {' \
   '            if end < now { // knife' \
   a_keys_end_is_on_the_minute_and_within_a_year
# SL4 an --until a minute past a year is taken
pl '            if end > now + u64::from(MAX_DAYS) * DAY_SECS {' \
   '            if end > now + u64::from(MAX_DAYS) * DAY_SECS + 60 { // knife' \
   a_keys_end_is_on_the_minute_and_within_a_year
# SL5 an --until without its Z is taken
pl "    if b.len() != 13 || b[12] != b'Z' || !b[..12].iter().all(u8::is_ascii_digit) {" \
   "    if b.len() != 13 || (b[12] != b'Z' && b[12] == b'z') || !b[..12].iter().all(u8::is_ascii_digit) { // knife" \
   a_keys_end_is_on_the_minute_and_within_a_year
# SL6 a revoked member removes
pl '        return Err(SshKeyBad::MemberRevoked);' \
   '        let _ = SshKeyBad::MemberRevoked; // knife' \
   who_may_remove_which_key_is_read_from_the_roster
# SL7 an admin removes someone else's key
pl '    if !own && !(byer.roles.contains(&Role::Owner) && administers(byer, code)) {' \
   '    if !own && !(byer.roles.contains(&Role::Owner) || administers(byer, code)) { // knife' \
   who_may_remove_which_key_is_read_from_the_roster
# SL8 one's own key is removed without administering the site
pl '    if own && !administers(byer, code) {' \
   '    if own && !administers(byer, code) && byer.keys.is_empty() { // knife' \
   who_may_remove_which_key_is_read_from_the_roster
# SL9 a key is named at a site it does not open
pl '            if named && k.usage == KeyUse::Ssh && k.sites.iter().any(|s| s == code) {' \
   '            if named && k.usage == KeyUse::Ssh && (k.sites.iter().any(|s| s == code) || code.len() > 1) { // knife' \
   a_remove_names_one_ssh_key_of_one_site_of_the_tenant
# SL10 another tenant's site is taken
pl '        Some(t) if t != read.tenant_id => Err(SshKeyBad::TenantMismatch),' \
   '        Some(t) if t != read.tenant_id && t.is_empty() => Err(SshKeyBad::TenantMismatch), // knife' \
   a_remove_names_one_ssh_key_of_one_site_of_the_tenant
# SL11 a second remove writes its own time over the first
pl '    if key.get("revoked").is_some_and(|r| !r.is_null()) {' \
   '    if key.get("revoked").is_some_and(|r| !r.is_null()) && false { // knife' \
   a_remove_names_one_ssh_key_of_one_site_of_the_tenant
# SA1-SA11 (18992 12-10, P2a-0 r1 §2 §3 §6, afb95 N1): add waits for the migration, needs a member who administers
# the site and the fingerprint expected; a sheet's ticket only for our own tenants; a request only when it is this
# tenant's, site's and member's, confirmed, unused and holds this key; never another member's or a revoked key.
# SA1 a roster with keys not migrated takes an add
pl '    if roster::unmigrated_ssh_keys(&read) > 0 {' \
   '    if roster::unmigrated_ssh_keys(&read) > 99 { // knife' \
   an_add_is_refused_for_the_wrong_site_member_key_or_fingerprint
# SA2 a member who does not administer the site adds
pl '    if !administers(member, ask.code) {' \
   '    if !administers(member, ask.code) && ask.days == Some(0) { // knife' \
   an_add_is_refused_for_the_wrong_site_member_key_or_fingerprint
# SA3 another fingerprint than expected is taken
pl '        Some(fp) if fp != ask.fingerprint => return Err(SshKeyBad::ExpectFpMismatch),' \
   '        Some(fp) if fp != ask.fingerprint && fp.is_empty() => return Err(SshKeyBad::ExpectFpMismatch), // knife' \
   an_add_is_refused_for_the_wrong_site_member_key_or_fingerprint
# SA4 a sheet's ticket for a tenant not ours
pl '            if internal.contains(&tenant) {' \
   '            if internal.contains(&tenant) || internal.is_empty() { // knife' \
   a_ticket_must_be_ours_or_the_members_confirmed_request_for_this_key
# SA5 a request for another site
pl '                && req_text(r, "site") == Some(ask.code)' \
   '                && (req_text(r, "site") == Some(ask.code) || ask.code.len() > 1) // knife' \
   a_ticket_must_be_ours_or_the_members_confirmed_request_for_this_key
# SA6 a used request again
pl '            if r.get("used_at").is_some_and(|v| !v.is_null()) {' \
   '            if r.get("used_at").is_some_and(|v| !v.is_null()) && false { // knife' \
   a_ticket_must_be_ours_or_the_members_confirmed_request_for_this_key
# SA7 a request not confirmed
pl '            if r.get("confirmed_at").is_none_or(Value::is_null) {' \
   '            if r.get("confirmed_at").is_none_or(Value::is_null) && false { // knife' \
   a_ticket_must_be_ours_or_the_members_confirmed_request_for_this_key
# SA8 a request holding another key
pl '            if req_text(r, "public_key") != Some(ask.key.line.as_str()) {' \
   '            if req_text(r, "public_key") != Some(ask.key.line.as_str()) && false { // knife' \
   a_ticket_must_be_ours_or_the_members_confirmed_request_for_this_key
# SA9 another member's key is added
pl '        Some((i, ..)) if i != mi => return Err(SshKeyBad::KeyOtherMember),' \
   '        Some((i, ..)) if i != mi && i > 99 => return Err(SshKeyBad::KeyOtherMember), // knife' \
   an_add_is_refused_for_the_wrong_site_member_key_or_fingerprint
# SA10 a revoked key comes back
pl '                    k.revoked,' \
   '                    k.revoked && false, // knife' \
   an_add_is_refused_for_the_wrong_site_member_key_or_fingerprint
# SA11 a key added at another site does not open it
pl '                sites.push(Value::String(String::from(ask.code)));' \
   '                let _ = (&sites, ask.code); // knife' \
   an_add_writes_one_key_for_one_site_until_its_end
# SA12 an earlier end is taken while the key opens another site (aeb5c L1 on 53e8aeca1d)
pl '            if elsewhere && sooner {' \
   '            if elsewhere && sooner && false { // knife' \
   an_add_writes_one_key_for_one_site_until_its_end
# SA13 a later end is refused and an earlier one taken
pl '                .is_some_and(|e| end.as_str() < e);' \
   '                .is_some_and(|e| end.as_str() > e); // knife' \
   an_add_writes_one_key_for_one_site_until_its_end
