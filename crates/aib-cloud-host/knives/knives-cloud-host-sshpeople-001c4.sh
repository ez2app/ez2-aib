#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SP1-SP18 (001c4 12-10, DESIGN-gate-signed-ops r8 12): letting a person in by ssh, and for longer, on the host; the
# customer's log of it; a site's own host key. Each knife must turn its own test red. Run from the repo root.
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
