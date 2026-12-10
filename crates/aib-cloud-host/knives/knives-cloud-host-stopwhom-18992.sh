#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SW1-SW14 (18992 12-10, DECISION-ssh-simple-first): a computer or a member is stopped with their own keys and everybody
# they let in, what may hide somebody is never done, and no line is written for who goes with them.
# Each knife, put in, must turn its test red. Run from the repo root.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1.rs" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked "$4"; }
# SW1 who they let in stays
k stopwhom '        if own || sponsor.is_some_and(|s| computers.iter().any(|c| c == s)) {' \
  '        if own || sponsor.is_some_and(|s| computers.iter().any(|c| c == s) && false) { // knife' \
  sshkeycmd::tests::who_is_stopped_goes_with_everybody_they_let_in
# SW2 their own key stays
k stopwhom '        if own || sponsor.is_some_and(|s| computers.iter().any(|c| c == s)) {' \
  '        if (own && false) || sponsor.is_some_and(|s| computers.iter().any(|c| c == s)) { // knife' \
  sshkeycmd::tests::who_is_stopped_goes_with_everybody_they_let_in
# SW3 everybody goes, whoever let them in
k stopwhom '        if own || sponsor.is_some_and(|s| computers.iter().any(|c| c == s)) {' \
  '        if own || sponsor.is_some_and(|s| computers.iter().any(|c| c == s) || true) { // knife' \
  sshkeycmd::tests::who_is_stopped_goes_with_everybody_they_let_in
# SW4 a computer whose file does not read is nobody's
k stopwhom '            Err(w) => left.push(format!("{w}:{id}")),' '            Err(w) => drop(w), // knife' \
  sshkeycmd::tests::what_may_hide_somebody_is_never_done
# SW5 an entry key is passed over
k stopwhom '            found.left.push(format!("entry_key:{id}"));' \
  '            found.left.extend(Some(format!("entry_key:{id}")).filter(|_| false)); // knife' \
  sshkeycmd::tests::what_may_hide_somebody_is_never_done
# SW6 done, though somebody may be hidden: the timer does not look again
k stopcmd '    if !f.left.is_empty() {' '    if !f.left.is_empty() && false { // knife' \
  sshkeycmd::tests::what_may_hide_somebody_is_never_done
# SW7 killed after the line on the list, the timer does not find the keys
k stopcmd '        if !list.ssh_key(&t, &k) && !keys.contains(&(t.clone(), k.clone())) {' \
  '        if !list.ssh_key(&t, &k) && !keys.contains(&(t.clone(), k.clone())) && false { // knife' \
  sshkeycmd::tests::the_timer_ends_the_stop_of_a_computer
# SW8 a computer that is not on the list reads as stopped
k stopcmd '    e.open.extend(unlisted);' '    e.open.extend(unlisted.filter(|_| false)); // knife' \
  sshkeycmd::tests::an_unwritten_line_for_a_computer_is_8
# SW9 an add that was already going on writes its line
k sshkeyhost '        self.none_barred(&tenant, text).map_err(WriteBad::Refused)?;' \
  '        let _ = self.none_barred(&tenant, text).map_err(WriteBad::Refused); // knife' \
  sshkeyhost::tests::a_line_is_not_written_once_its_sponsor_is_stopped
# SW10 the sponsor is asked for, its member is not
k stopwhom '            stopped |= list.computer(c) || file.is_none_or(|f| list.member(tenant, &f.member));' \
  '            stopped |= list.computer(c) || file.is_none_or(|f| list.member(tenant, &f.member) && false); // knife' \
  sshkeyhost::tests::a_line_is_not_written_once_its_sponsor_is_stopped
# SW11 adding somebody else brings back who went with a computer
k sshkeycmd '            || m.sponsor.as_ref().is_some_and(|s| stopped.computer(s));' \
  '            || m.sponsor.as_ref().is_some_and(|s| stopped.computer(s) && false); // knife' \
  sshkeycmd::tests::an_add_makes_no_line_for_whom_a_stopped_computer_let_in
# SW12 done without the roster read once more: who was another computer's for a moment stays in
k stopcmd '    let Some(f) = found(host, whom) else {' \
  '    let Some(f) = found(host, whom).map(|f| Found { people: Vec::new(), ..f }) else { // knife' \
  sshkeycmd::tests::who_was_anothers_for_a_moment_is_still_put_out
# SW13 done though another operation holds the host lock
k stopcmd '        match under_lock(host, at, |host, held, _| last_look(host, held, whom)) {' \
  '        match under_lock(host, at, |host, held, _| last_look(host, held, whom)).or_else(|w| if host.set_whom_done(whom) { Ok(Last::Done) } else { Err(w) }) { // knife' \
  sshkeycmd::tests::who_was_anothers_for_a_moment_is_still_put_out
# SW14 done though an operation that was killed may still be put back
k stopcmd '    if !open.is_ok_and(|o| o.is_empty()) {' '    if !open.is_ok_and(|o| o.is_empty() || true) { // knife' \
  sshkeycmd::tests::who_was_anothers_for_a_moment_is_still_put_out
