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
  '        self.rows.iter().any(|r| r.kind == Kind::Entry && r.value.ends_with(&format!("/{fp}")) && !tenant.is_empty()) // knife' \
  what_is_added_is_found_as_itself_only
# EN4 an entry line without its tenant is written
t "            Kind::SshKey | Kind::Entry => value" \
  "            Kind::Entry => value.split_once('/').is_none_or(|(t, k)| valid_code(t) && fp_ok(k)), Kind::SshKey => value // knife" \
  all_of_them_or_none
# EN5 entry lines are counted in the ssh keys' half (001c4 r3: the old knife on adds_ssh_key could not bite; red on entry_lines_counted_in_ssh_half)
t '        .filter(|r| r.kind == Kind::SshKey)' \
  '        .filter(|r| matches!(r.kind, Kind::SshKey | Kind::Entry)) // knife' \
  entry_lines_take_no_room_of_the_ssh_keys
# EN6 an entry key is an ssh key
t '        self.has(Kind::SshKey, &format!("{tenant}/{fp}"))' \
  '        self.has(Kind::SshKey, &format!("{tenant}/{fp}")) || self.has(Kind::Entry, &format!("{tenant}/{fp}")) // knife' \
  what_is_added_is_found_as_itself_only
# SC1-SC8 (DESIGN-card-revoke r4 3a, tests 1, 2, 14): `stop card` lists the serial first, takes out the binding only of
# the sheet's card, and is never 0 for a serial the host has no card of.
c() { python3 -I scripts/knife.py crates/aib-cloud-host/src/stopcard.rs "$1" "$2" \
        --expect-fail "stopcard::tests::$3" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "stopcard::tests::$3"; }
# SC1 a card of another computer is taken for the sheet's
c '    if card.computer != sheet.computer {' '    if false { // knife' a_serial_not_as_the_sheet_says_is_never_0
# SC2 a computer of another customer is taken for the sheet's
c '        Ok(Some(m)) if m.customer != sheet.customer => {' '        Ok(Some(m)) if false && m.customer != sheet.customer => { // knife' \
  a_serial_not_as_the_sheet_says_is_never_0
# SC3 a serial the host has no card of ends with 0
c '            (None, Found::Unknown) => 4,' '            (None, Found::Unknown) => 0, // knife' a_serial_not_as_the_sheet_says_is_never_0
# SC4 a card file that is not read is taken for none
c '        Err(w) => return Found::Unread(w),' '        Err(_) => return Found::Unknown, // knife' nothing_unbound_before_the_list
# SC5 a binding of another key is done
c '        Bound::No => Err((Some("other"), "bound_otherwise".to_owned())),' '        Bound::No => Ok("other"), // knife' \
  a_binding_of_another_key_or_no_gate_is_8
# SC6 a binding is not read back after it is taken out
c '            if b.unbind(&c.serial, &c.key) && b.look(&c.serial, &c.key) == Bound::Free {' \
  '            if b.unbind(&c.serial, &c.key) || true { // knife' a_binding_kept_is_8_until_run_again
# SC7 the serial is not what goes on the list
c '    if let Err(w) = host.list_rows(&[(Kind::Serial, sheet.serial.clone())], why) {' \
  '    if let Err(w) = host.list_rows(&[], why) { // knife' a_card_is_listed_then_unbound_and_no_other
# SC8 a sheet out of shape is read (001c4 r4: `(true)` did not compile under -D warnings; the three are still called)
c '        (hex_code(serial) && computer_ok(computer) && name_ok(customer)).then(|| Sheet {' \
  '        (hex_code(serial) | computer_ok(computer) | name_ok(customer) | true).then(|| Sheet { // knife' show_writes_nothing
# SC9-SC11 (r4 3b): a computer or a member stops every card of its computers, no other, and a card file not read is said
c '            Ok(Some(c)) if computers.contains(&c.computer) => out.push(CardEnded {' \
  '            Ok(Some(c)) if computers.contains(&c.computer) || true => out.push(CardEnded { // knife' a_computer_takes_its_cards_with_it
c '            Err(w) => out.push(unread(&s, w)),' '            Err(_) => {} // knife' a_card_file_unread_is_named_not_skipped
python3 -I scripts/knife.py crates/aib-cloud-host/src/stopwhom.rs \
  '        Whom::Member { tenant, member } => computers_of(host, tenant, member, &mut left),' \
  '        Whom::Member { .. } => { left.clear(); host.computers().unwrap_or_default() } // knife' \
  --expect-fail stopcard::tests::a_computer_takes_its_cards_with_it \
  -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host stopcard::tests::a_computer_takes_its_cards_with_it
# EF1-EF4 (r4 3d): the entry's key file loses only that key's line at that tenant, in a safe place, read back
e() { python3 -I scripts/knife.py crates/aib-cloud-host/src/entryfile.rs "$1" "$2" \
        --expect-fail "entryfile::tests::$3" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "entryfile::tests::$3"; }
# EF1 the key goes at every tenant
e '    tenant_of(line) == Some(tenant) && fingerprints(line).iter().any(|f| f == fp)' \
  '    !tenant.is_empty() && fingerprints(line).iter().any(|f| f == fp) // knife' only_that_key_at_that_tenant_goes
# EF2 the tenant is not cut at the command's quote
e "    let t = words.next()?.split('\"').next()?;" '    let t = words.next()?; // knife' the_tenant_is_the_commands
# EF3 a folder others may write is written in
e '    dir_safe(path, owner).map_err(WriteBad::Refused)?;' '    let _ = dir_safe(path, owner); // knife' an_unsafe_place_is_refused
# EF4 a comment is read as a line
e "    if line.trim_start().starts_with('#') {" '    if false { // knife' the_tenant_is_the_commands
# EK1-EK6 (r4 3d, 3e; afb95 L1, L2): an entry key is listed first, then taken out; a computer's sheet must say its keys
k() { python3 -I scripts/knife.py crates/aib-cloud-host/src/stopentry.rs "$1" "$2" \
        --expect-fail "stopentry::tests::$3" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "stopentry::tests::$3"; }
# EK1 (L1) a key that is not the member's is stopped in their name
k '            Some(f) => Err(format!("entry_key_not_members:{}", end_of(f))),' '            Some(_) => Ok(fps.clone()), // knife' \
  a_sheet_holds_to_the_member
# EK2 (L2) `none` says nothing of the member's open keys
k '        EntryAsk::None => theirs.iter().filter(|k| !k.revoked).cloned().collect(),' '        EntryAsk::None => theirs.iter().filter(|_| false).cloned().collect(), // knife' \
  a_sheet_holds_to_the_member
# EK3 a line is taken out though the list was not written
k '    if !listed {' '    if false { // knife' an_entry_key_is_listed_then_taken_out
# EK4 a key nowhere ends with 0
k '    e.unknown = e.why.is_none() && e.lines == 0 && !before;' '    e.unknown = false && !before; // knife' an_entry_key_is_listed_then_taken_out
# EK5 the timer takes up every entry line, there or not
k '            Ok(false) => {}' '            Ok(false) => out.push(end_entry(host, t, k, true)), // knife' an_entry_key_is_listed_then_taken_out
# EK6 a computer is stopped without a word of its entry keys
python3 -I scripts/knife.py crates/aib-cloud-host/src/stopline.rs \
  '        (Kind::Computer, None, Some(_)) => return Err("entry_key_needed"),' '        (Kind::Computer, None, Some(_)) => {} // knife' \
  --expect-fail stopline::tests::only_the_two_commands_are_read \
  -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host stopline::tests::only_the_two_commands_are_read
# LO1-LO3 (r4 3c, test 7): a lost computer's card keys, and the other customers who go with them, are said
c '            Found::Card(c) => Some(c.key.clone()),' '            Found::Card(_) => None, // knife' a_lost_computer_says_who_goes_with_its_key
c '            Ok(Some(c)) if c.computer != id && keys.contains(&c.key) => {' '            Ok(Some(c)) if (c.computer != id || true) && keys.contains(&c.key) => { // knife' \
  a_lost_computer_says_who_goes_with_its_key
python3 -I scripts/knife.py crates/aib-cloud-host/src/stopline.rs \
  '        (Kind::Member, _, _) if lost => return Err("lost_is_a_computer"),' '        // knife' \
  --expect-fail stopline::tests::only_the_two_commands_are_read \
  -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host stopline::tests::only_the_two_commands_are_read
# RO1-RO5 (r4 3d, 3f): entry lines and rules name their key; a stopped key gets neither; H14 takes the keyed rule only in hex
r() { python3 -I scripts/knife.py crates/aib-cloud/src/roster.rs "$1" "$2" \
        --expect-fail "roster::tests::$3" -- cargo test -p aib-cloud --locked --lib "roster::tests::$3"; }
# RO1 any word is taken for a key's hex
r "    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))" \
  "    !s.is_empty() || s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) // knife" a_keyed_line_has_its_rule_and_a_stopped_key_neither
# RO2 a key the host says is stopped gets a rule all the same
r '                    if let Some(hex) = key_of(&r.tenant_id, &k.public_key).filter(|h| key_hex_ok(h))' \
  '                    if let Some(hex) = key_of(&r.tenant_id, &k.public_key).or(Some("0".repeat(64))) // knife' \
  a_keyed_line_has_its_rule_and_a_stopped_key_neither
# RO3 a stopped key is written back to the entry lines
python3 -I scripts/knife.py crates/aib-cloud-host/src/rostercmd.rs '    if list.entry_key(tenant, &fp) {' '    if list.entry_key(tenant, &fp) && false { // knife' \
  --expect-fail rostercmd::tests::a_stopped_entry_key_is_not_written_back \
  -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host rostercmd::tests::a_stopped_entry_key_is_not_written_back
# RO4 H14 takes a keyed rule with any word for the key
python3 -I scripts/knife.py crates/aib-cloud/src/verify.rs \
  '            crate::roster::key_hex_ok(k) && entry_rule_args(&unkeyed)' \
  '            !k.is_empty() && entry_rule_args(&unkeyed) // knife' \
  --expect-fail verify::tests::h14_the_entry_sudoers_file_is_the_generated_one \
  -- cargo test -p aib-cloud --locked --lib verify::tests::h14_the_entry_sudoers_file_is_the_generated_one
# CU1-CU4 (r4 3f, tests 4, 5, 12, 13): every customer line asks the stopped list; member or key on it at its tenant is refused
u() { python3 -I scripts/knife.py crates/aib-cloud-host/src/customercmd.rs "$1" "$2" \
        --expect-fail customercmd::tests::every_line_asks_the_stopped_list \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host customercmd::tests::every_line_asks_the_stopped_list; }
# CU1 a list that does not read lets everyone in
u '    let list = list.map_err(|_| (3, "unavailable"))?;' '    let Ok(list) = list else { return Ok(()); }; // knife'
# CU2 a stopped member is let in
u '    if member.is_some_and(|m| list.member(tenant, m)) {' '    if member.is_some_and(|m| list.member(tenant, m)) && false { // knife'
# CU3 a stopped entry key is let in
u '        Some(Some(fp)) if list.entry_key(tenant, &fp) => Err((2, "refused")),' '        Some(Some(_)) if false => Err((2, "refused")), // knife'
# CU4 any word is taken for the key
u '    if key.is_some_and(|k| !aib_cloud::roster::key_hex_ok(k)) {' '    if false { // knife'
# OF1-OF5 (afb95 REVIEW 8bacb383fd L1, N1): a stop of a computer reads what the entry's key file still lets the member in, not only the roster
# OF1 a line still open says 0
k '            let rc = if open.is_empty() { 0 } else { 4 };' \
  '            let rc = if open.is_empty() { 0 } else { 0 }; // knife' the_key_file_says_what_is_still_open
# OF2 a stopped member's lines are said open (0e6a93df0b L1: by the customer command's own rule)
python3 -I scripts/knife.py crates/aib-cloud-host/src/customercmd.rs '    if member.is_some_and(|m| list.member(tenant, m)) {' \
  '    if member.is_some_and(|m| list.member(tenant, m)) && false { // knife' \
  --expect-fail stopentry::tests::the_key_file_says_what_is_still_open \
  -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host stopentry::tests::the_key_file_says_what_is_still_open
# OF3 another member's lines at the tenant are taken for theirs
e '                Some(_) => continue,' '                Some(_) => Some(member.to_owned()), // knife' a_members_lines_are_found
# OF4 stop computer does not pass on what the key file still lets in
python3 -I scripts/knife.py crates/aib-cloud-host/src/stopline.rs '                        open_rc = rc;' '                        open_rc = rc.min(0); // knife' \
  --expect-fail sshkeycmd::tests::a_stopped_computer_says_what_the_key_file_still_lets_in \
  -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host sshkeycmd::tests::a_stopped_computer_says_what_the_key_file_still_lets_in
# OF5 (N1) a line of the key without its tenant is passed over
e '            if text.lines().any(|l| untenanted(l, fp)) {' \
  '            if text.lines().any(|l| untenanted(l, fp)) && false { // knife' a_line_without_its_tenant_is_named
# OF6-OF7 (afb95 REVIEW b3c15782c L1, N1): a line written before P4-a names no member, and is open
# OF6 a line without --member is passed over: no roster and such a line says 0
e '                None => None,' '                None => continue, // knife' an_old_line_without_its_member_is_open
# OF7 (N1) a key's line without a tenant is passed over when a computer is stopped
e '            if fingerprints(l).iter().any(|f| untenanted(l, f)) {' \
  '            if fingerprints(l).iter().any(|f| untenanted(l, f)) && false { // knife' an_old_line_without_its_member_is_open
# OF8-OF10 (afb95 REVIEW 0e6a93df0b L1): a line is closed only as the customer command closes it
# OF8 a stopped member closes every line, the old ones naming no member too: 0, yet they let in
k '    match host.member_entries(tenant, member) {' \
  '    if list.member(tenant, member) { return (Vec::new(), 0); } match host.member_entries(tenant, member) { // knife' \
  the_key_file_says_what_is_still_open
# OF9 a stopped key closes a line that does not name it with --key
k '    crate::customercmd::line_gate(list, tenant, m, k).is_ok()' \
  '    crate::customercmd::line_gate(list, tenant, m, k).is_ok() && !list.entry_key(tenant, &l.fp) // knife' \
  the_key_file_says_what_is_still_open
# OF10 the customer command's rule is not asked: every line is open
k '    let (m, k) = (l.member.as_deref(), l.key.as_deref());' \
  '    let (m, k) = (l.member.as_deref(), l.key.as_deref()); if l.fp.is_empty() || true { return true; } // knife' \
  the_key_file_says_what_is_still_open
