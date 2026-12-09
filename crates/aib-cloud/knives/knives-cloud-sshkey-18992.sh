#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# SK1-SK12, SR1-SR18 (18992 12-09, customer ssh P1: DESIGN-customer-sshkey r7 §10, PLAN split r1): a customer's ssh key
# is one of three kinds, read down to its structure (inner kind, ed25519 32 bytes, nistp256 65 bytes from 0x04, an
# "ssh:" application, nothing after), its base64 the one the host writes back; the jump block has the lines the design
# asks for; a roster ssh key's end (on the minute) and sites (in the member's reach) are read strictly when written,
# an entry key has neither; an ssh key without them (not migrated, r7 §3) opens nothing and stops nothing else; the
# jump and site lines open one site, until the key's end, to the site's own bridge address.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sk() { python3 -I scripts/knife.py crates/aib-cloud/src/sshkey.rs "$1" "$2" --expect-fail "sshkey::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "sshkey::tests::$3"; }
ro() { python3 -I scripts/knife.py crates/aib-cloud/src/roster.rs "$1" "$2" --expect-fail "roster::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "roster::tests::$3"; }
# SK1 a line over the limit is taken
sk "    if line.len() > MAX_KEY_LINE || line.contains(['\n', '\r']) {" \
   "    if line.len() > MAX_KEY_LINE * 2 || line.contains(['\n', '\r']) { // knife" \
   options_comments_and_other_kinds_are_refused
# SK2 a comment after the key is taken
sk '    let (Some(kind), Some(text), None) = (parts.next(), parts.next(), parts.next()) else {' \
   '    let (Some(kind), Some(text), _) = (parts.next(), parts.next(), parts.next()) else { // knife' \
   options_comments_and_other_kinds_are_refused
# SK3 another standard of base64 (spare bits set) is taken
sk '    if base64_encode(&blob) != text {' \
   '    if base64_encode(&blob).len() != text.len() { // knife' \
   only_the_one_standard_base64_is_taken
# SK4 the inner kind is not read
sk '    if wire_string(&mut rest).ok_or(bad)? != kind.as_str().as_bytes() {' \
   '    if wire_string(&mut rest).ok_or(bad)? != kind.as_str().as_bytes() && false { // knife' \
   the_structure_of_each_kind_is_read
# SK5 an ed25519 point of another length
sk '            if wire_string(&mut rest).ok_or(bad)?.len() != 32 {' \
   '            if wire_string(&mut rest).ok_or(bad)?.len() > 64 { // knife' \
   the_structure_of_each_kind_is_read
# SK6 another curve
sk '            if wire_string(&mut rest).ok_or(bad)? != b"nistp256" {' \
   '            if wire_string(&mut rest).ok_or(bad)?.is_empty() { // knife' \
   the_structure_of_each_kind_is_read
# SK7 a compressed point
sk '            if point.len() != 65 || point.first() != Some(&0x04) {' \
   '            if point.len() != 65 || point.first() == Some(&0x00) { // knife' \
   the_structure_of_each_kind_is_read
# SK8 an application other than ssh:
sk '        if !application.starts_with(b"ssh:") {' \
   '        if application.is_empty() { // knife' \
   the_structure_of_each_kind_is_read
# SK9 bytes after the key
sk '    if rest.is_empty() {' \
   '    if rest.len() < 8 { // knife' \
   the_structure_of_each_kind_is_read
# SK10 the jump block leaves the forced command out
sk '\tForceCommand /usr/sbin/nologin' \
   '\t# ForceCommand /usr/sbin/nologin' \
   the_jump_block_has_every_line_the_design_asks_for
# SK11 the jump block forwards both ways
sk '\tAllowTcpForwarding local' \
   '\tAllowTcpForwarding yes' \
   the_jump_block_has_every_line_the_design_asks_for
# SK12 a security key's application is not read at all
sk '    if kind.is_security_key() {' \
   '    if kind.is_security_key() && false { // knife' \
   the_structure_of_each_kind_is_read
# SR1 an end with seconds
ro '    is_time(s) && s.get(17..19) == Some("00")' \
   '    is_time(s) || s.get(17..19) == Some("00") // knife' \
   an_ssh_keys_end_and_sites_are_read_strictly_and_an_entry_key_has_neither
# SR2 a key opens a site outside the member's reach
ro '        if sites.iter().any(|s| !reach.contains(s)) {' \
   '        if sites.iter().any(|s| !reach.contains(s)) && false { // knife' \
   an_ssh_keys_end_and_sites_are_read_strictly_and_an_entry_key_has_neither
# SR3 an entry key with an end
ro '                        && k.get("expires").is_none()' \
   '                        && (k.get("expires").is_none() || k.get("expires").is_some()) // knife' \
   an_ssh_keys_end_and_sites_are_read_strictly_and_an_entry_key_has_neither
# SR4 an entry key with sites
ro '                        && k.get("sites").is_none();' \
   '                        && (k.get("sites").is_none() || k.get("sites").is_some()); // knife' \
   an_ssh_keys_end_and_sites_are_read_strictly_and_an_entry_key_has_neither
# SR5 a key still opens at its end
ro '            if opens(k, site) && end > now {' \
   '            if opens(k, site) && end >= now { // knife' \
   the_jump_and_site_lines_open_one_site_until_the_key_ends
# SR6 a key opens every site of the member
ro '    k.usage == KeyUse::Ssh && !k.revoked && k.sites.iter().any(|s| s == site)' \
   '    k.usage == KeyUse::Ssh && !k.revoked && (k.sites.iter().any(|s| s == site) || !site.is_empty()) // knife' \
   the_jump_and_site_lines_open_one_site_until_the_key_ends
# SR7 a revoked key still opens
ro '    k.usage == KeyUse::Ssh && !k.revoked && k.sites.iter().any(|s| s == site)' \
   '    k.usage == KeyUse::Ssh && (!k.revoked || k.revoked) && k.sites.iter().any(|s| s == site) // knife' \
   the_jump_and_site_lines_open_one_site_until_the_key_ends
# SR8 the host's own bridge address as the site's
ro '    let on_bridge = Ip::parse(ct).is_ok() && ct.starts_with("10.77.") && ct != HOP_FROM;' \
   '    let on_bridge = Ip::parse(ct).is_ok() && ct.starts_with("10.77.") && (ct != HOP_FROM || !ct.is_empty()); // knife' \
   the_jump_and_site_lines_open_one_site_until_the_key_ends
# SR9 an address off the bridge
ro '    let on_bridge = Ip::parse(ct).is_ok() && ct.starts_with("10.77.") && ct != HOP_FROM;' \
   '    let on_bridge = Ip::parse(ct).is_ok() && ct.starts_with("10.7") && ct != HOP_FROM; // knife' \
   the_jump_and_site_lines_open_one_site_until_the_key_ends
# SR10 the end written with its seconds
ro '    for (from, to) in [(0, 4), (5, 7), (8, 10), (11, 13), (14, 16)] {' \
   '    for (from, to) in [(0, 4), (5, 7), (8, 10), (11, 13), (14, 16), (17, 19)] { // knife' \
   the_jump_and_site_lines_open_one_site_until_the_key_ends
# SR11 a `now` that is not a time
ro '    if !is_time(now) {' \
   '    if now.is_empty() { // knife' \
   the_jump_and_site_lines_open_one_site_until_the_key_ends
# SR12 a member who may not administer the site
ro '    reaches && m.roles.iter().any(|r| r.may(Operation::Administer))' \
   '    reaches && (m.roles.iter().any(|r| r.may(Operation::Administer)) || reaches) // knife' \
   the_jump_and_site_lines_open_one_site_until_the_key_ends
# SR13 a key not migrated (no sites) refuses the whole roster, entry lines with it
ro '        None => Vec::new(),' \
   '        None => return Err(Bad::Key), // knife' \
   an_ssh_key_not_migrated_opens_nothing_and_stops_nothing_else
# SR14 a key without sites is not counted as left to migrate
ro '            k.usage == KeyUse::Ssh && !k.revoked && (k.expires.is_none() || k.sites.is_empty())' \
   '            k.usage == KeyUse::Ssh && !k.revoked && (k.expires.is_none() || k.sites.len() > 99) // knife' \
   an_ssh_key_not_migrated_opens_nothing_and_stops_nothing_else
# SR15 a key with no end opens until a far-off one (every line, the old shape too)
ro '            let Some(end) = k.expires.as_deref() else {' \
   '            let Some(end) = k.expires.as_deref().or(Some("9999-12-31T23:59:00Z")) else { // knife' \
   an_ssh_key_not_migrated_opens_nothing_and_stops_nothing_else
# SR16 a revoked key is counted as left to migrate (001c4 L2)
ro '            k.usage == KeyUse::Ssh && !k.revoked && (k.expires.is_none() || k.sites.is_empty())' \
   '            k.usage == KeyUse::Ssh && (!k.revoked || k.revoked) && (k.expires.is_none() || k.sites.is_empty()) // knife' \
   an_ssh_key_not_migrated_opens_nothing_and_stops_nothing_else
# SR17 an end that is no real day or time (001c4 N1)
ro '    is_time(s) && s.get(17..19) == Some("00") && crate::fresh::created_secs(s).is_some()' \
   '    is_time(s) && s.get(17..19) == Some("00") && (crate::fresh::created_secs(s).is_some() || !s.is_empty()) // knife' \
   an_ssh_keys_end_and_sites_are_read_strictly_and_an_entry_key_has_neither
# SR18 the old-shape line without its end (afb95 L1)
ro '        .map(|(key, end, who)| format!("restrict,pty,expiry-time=\"{end}\" {key} {who}"))' \
   '        .map(|(key, end, who)| format!("restrict,pty {key} {who}{}", &end[..0])) // knife' \
   only_an_owner_or_admin_gets_a_login_into_the_site
