#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SP1-SP39 (001c4 12-10, DESIGN-gate-signed-ops r8 12): letting a person in by ssh, and for longer, on the host; the
# customer's log of it; a site's own host key; stopping them; what an owner reads of it. Each knife must turn its own test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# SP1 the card is not asked again under the lock
k sshpeople.rs '    (looks.card)().map_err(refused)?;' '    let _ = (looks.card)(); // knife' sshpeople::tests::what_is_not_in_order_lets_nobody_in
# SP2 a host key two sites have
k sshpeople.rs '    (looks.hostkey)(&ask.site).map_err(refused)?;' '    let _ = (looks.hostkey)(&ask.site); // knife' sshpeople::tests::what_is_not_in_order_lets_nobody_in
# SP3 another tenant's site
k sshpeople.rs '        Ok(Some(s)) if s.tenant == ask.tenant => s,' '        Ok(Some(s)) if s.tenant == ask.tenant || true => s, // knife' sshpeople::tests::what_is_not_in_order_lets_nobody_in
# SP4 a stopped key
k sshpeople.rs '    if stopped.ssh_key(&ask.tenant, &ask.fingerprint) {' '    if stopped.ssh_key(&ask.tenant, &ask.fingerprint) && false { // knife' sshpeople::tests::what_is_not_in_order_lets_nobody_in
# SP5 the person of a computer stopped a moment ago
k sshpeople.rs '            if stopped.computer(&sponsor) {' '            if stopped.computer(&sponsor) && false { // knife' sshpeople::tests::a_stopped_sponsor_s_person_is_not_let_in_for_longer
# SP6 let in though the customer's log does not say so
k sshpeople.rs '        (looks.log)(&ask.tenant, &line).map_err(|()| refused("log_unwritten"))' '        (looks.log)(&ask.tenant, &line).or_else(|()| Ok(())) // knife' sshpeople::tests::nobody_is_let_in_unlogged
# SP7 over anybody's half
k sshpeople.rs '                if o.fp == ask.fingerprint' '                if (o.fp == ask.fingerprint || true) // knife' sshpeople::tests::half_of_it_is_ended_by_letting_them_in_for_longer
# SP8 the record of the half stays for ever
k sshpeople.rs '    for op in over {' '    for op in over.into_iter().skip(1) { // knife' sshpeople::tests::half_of_it_is_ended_by_letting_them_in_for_longer
# SP9 an operation that changed nothing stops the next
k sshpeople.rs '    for o in read()?.iter().flatten() {' '    for o in read()?.iter().flatten().skip(1) { // knife' sshpeople::tests::one_that_changed_nothing_is_closed_by_the_next
# SP10 a busy host is refused at once
k sshpeople.rs '            (Err(e), None) if busy(&e) && waited < LOCK_TRIES => {' '            (Err(e), None) if busy(&e) && waited < LOCK_TRIES && false => { // knife' sshpeople::tests::a_busy_host_is_waited_for_a_minute
# SP11 half of it is said to be nothing
k sshpeople.rs '        Err(CmdBad::Stuck(_)) => Done::NeedsRecovery("ssh_half_done"),' '        Err(CmdBad::Stuck(_)) => Done::Failed("ssh_half_done"), // knife' sshpeople::tests::the_page_is_told_words_it_knows_and_never_done_for_half
# SP12 a piece of a line is kept in the middle of the log
k sshpeoplelog.rs '        f.set_len(end)?;' '        let end = { let _ = end; f.metadata()?.len() }; // knife' sshpeoplelog::tests::a_piece_left_by_a_power_cut_is_no_line
# SP13 a log that cannot be read is an empty one
k sshpeoplelog.rs '        Err(_) => return None,' '        Err(_) => return none(), // knife' sshpeoplelog::tests::what_cannot_be_read_is_not_nothing
# SP14 a value with a line of its own
k sshpeoplelog.rs '        (all.iter().all(word) && text.len() <= LINE_MAX).then_some(text)' '        ((all.iter().all(word) || true) && text.len() <= LINE_MAX).then_some(text) // knife' sshpeoplelog::tests::what_cannot_be_read_is_not_nothing
# SP15 the oldest come first
k sshpeoplelog.rs '    let last = text.lines().rev().take(SHOWN);' '    let last = text.lines().take(SHOWN); // knife' sshpeoplelog::tests::the_newest_fifty_come_first
# SP16 a host key of any kind
k sitehostkey.rs '    (line.starts_with("ssh-ed25519 ") && key.line == line).then_some(line)' '    (key.line == line).then_some(line) // knife' sitehostkey::tests::a_host_key_is_one_whole_ed25519_line
# SP17 two sites with one host key
k sitehostkey.rs '            return Err("hostkey_shared");' '            let _ = "hostkey_shared"; // knife' sitehostkey::tests::a_key_two_sites_have_is_neither_s
# SP18 a record that cannot be read is another key's
k sitehostkey.rs '        if other != code && recorded(&record(&path).ok_or(UNREAD)?) == Some(mine.as_str()) {' '        if other != code && recorded(&record(&path).unwrap_or_default()) == Some(mine.as_str()) { // knife' sitehostkey::tests::a_key_two_sites_have_is_neither_s
# SP19 a line still in the file is said to be only a connection
k sshpeople.rs '    Done::NeedsRecovery(if out && !open.is_empty() {' '    Done::NeedsRecovery(if (out || true) && !open.is_empty() { // knife' sshpeople::tests::a_stop_is_done_only_when_they_are_out_and_cut
# SP20 not on the list, and said to be only a connection
k sshpeople.rs '        l.key.is_some() && there.is_some_and(|t| t.is_ok_and(|t| !t.iter().any(|k| k == fp)))' '        (l.key.is_some() || true) && there.is_none_or(|t| t.is_ok_and(|t| !t.iter().any(|k| k == fp))) // knife' sshpeople::tests::a_stop_is_done_only_when_they_are_out_and_cut
# SP21 done though the customer's log does not say so
k sshpeople.rs '        return if logged {' '        return if logged || true { // knife' sshpeople::tests::a_stop_is_done_only_when_they_are_out_and_cut
# SP22 any fingerprint fills the stopped list
k sshpeople.rs '    if nowhere(host, at, tenant, fp) {' '    if nowhere(host, at, tenant, fp) && false { // knife' sshpeople::tests::a_key_the_customer_does_not_have_is_not_stopped
# SP23 sent to a site whose host key another site has
k sshpeopleread.rs '    let site_key = sitehostkey::own(at.records, &row.site, &read).ok()?;' '    let _ = sitehostkey::own(at.records, &row.site, &read); let site_key = serde_json::from_str::<Value>(&read(&at.records.join(format!("{}.json", row.site)), 262144)?).ok()?.get("ssh_hostkey")?.as_str()?.to_owned(); // knife' sshpeopleread::tests::where_to_connect_is_ten_lines
# SP24 a jump file that is not two lines
k sshpeopleread.rs '    (named && n > 0 && text == format!("host {host}\nport {n}\n")).then_some((host, n))' '    (named && n > 0).then_some((host, n)) // knife' sshpeopleread::tests::where_to_connect_is_ten_lines
# SP25 any word is a host
k sshpeopleread.rs '    (named && n > 0 && text == format!("host {host}\nport {n}\n")).then_some((host, n))' '    ((named || true) && n > 0 && text == format!("host {host}\nport {n}\n")).then_some((host, n)) // knife' sshpeopleread::tests::where_to_connect_is_ten_lines
# SP26 on the list is said to be out, whoever is still in
k sshpeopleread.rs '        let out_for_good = if listed { shut } else { gone };' '        let out_for_good = if listed { shut || true } else { gone }; // knife' sshpeopleread::tests::everybody_let_in_has_a_line_that_says_how_they_stand
# SP27 somebody whose sponsor was stopped is shown as let in
k sshpeopleread.rs '        } else if listed || left {' '        } else if listed || (left && false) { // knife' sshpeopleread::tests::everybody_let_in_has_a_line_that_says_how_they_stand
# SP28 who ended is shown as let in
k sshpeopleread.rs '        } else if end <= now.as_str() {' '        } else if end <= now.as_str() && false { // knife' sshpeopleread::tests::everybody_let_in_has_a_line_that_says_how_they_stand
# SP29 anybody with a card reads who is let in
k cardcall.rs '        let needs = Needs::Owner;' '        let needs = READ; // knife' cardcall::tests::the_smaller_of_both_roles_holds
# SP30 an owner of some sites reads the people of all
k cardcall.rs '        ["ssh-users"] => ssh("ssh-users", Of::All, Does::SshUsers),' '        ["ssh-users"] => ssh("ssh-users", Of::Plan, Does::SshUsers), // knife' cardcall::tests::a_member_of_some_sites_reaches_those_only
# SP31 the gate does not hand root's answer on
k gate.rs '        "ssh-users" => Some("ssh-users"),' '        "ssh-users" => None, // knife' gate::tests::nothing_is_answered_without_roots_word
# SP32 who is in by a stopped member's computer is said to be in as before
k sshpeopleread.rs '            stopped.computer(sponsor) || member.is_some_and(|m| stopped.member(&who.tenant, &m));' '            stopped.computer(sponsor) || member.is_some_and(|m| stopped.member(&who.tenant, &m) && false); // knife' sshpeopleread::tests::everybody_let_in_has_a_line_that_says_how_they_stand
# SP33 revoked in the roster is said to be out, before the cut
k sshpeopleread.rs '        let out_for_good = if listed { shut } else { gone };' '        let out_for_good = (listed && shut) || gone; // knife' sshpeopleread::tests::everybody_let_in_has_a_line_that_says_how_they_stand
# SP34 done while the firewall keeps them out
k sshkeycmd.rs '        _ => Err(CmdBad::Stuck("hop_between".to_owned())),' '        _ => Ok(()), // knife' sshkeycmd::tests::a_failed_add_puts_back_what_it_wrote_last_first
# SP35 a hop that is neither on nor off is said to be as it was
k sshkeycmd.rs '            Ok(Some(false)) => WriteBad::RolledBack("hop_failed"),' '            Ok(_) => WriteBad::RolledBack("hop_failed"), // knife' sshkeycmd::tests::a_failed_add_puts_back_what_it_wrote_last_first
# SP36 on in the record only, and written all the same
k sshkeycmd.rs '    if site.hop_on && host.hop_state(code) != Ok(Some(true)) {' '    if site.hop_on && host.hop_state(code) != Ok(Some(true)) && false { // knife' sshkeycmd::tests::a_failed_add_puts_back_what_it_wrote_last_first
# SP37 a stopped sponsor's person is written again with the next one
k sshkeycmd.rs '            || m.sponsor.as_ref().is_some_and(|s| stopped.computer(s));' '            || m.sponsor.as_ref().is_some_and(|s| stopped.computer(s) && false); // knife' sshpeople::tests::letting_one_in_does_not_bring_back_a_stopped_sponsor_s_person
# SP38 and put back after a write that failed
k sshkeyhost.rs '                        !keys.iter().any(|k| out.contains(k))' '                        !keys.iter().any(|k| out.contains(k) && false) // knife' sshkeyhost::tests::a_line_is_not_written_once_its_sponsor_is_stopped
# SP39 a sponsor that cannot be told is one that is not stopped
k sshkeyhost.rs '                Err(_) => Err(stoplist::Bad::Unread),' '                Err(_) => self.read_stopped(), // knife' sshkeyhost::tests::a_line_is_not_written_once_its_sponsor_is_stopped
