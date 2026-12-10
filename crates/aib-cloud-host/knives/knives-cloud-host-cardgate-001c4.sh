#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# CG (001c4 12-10, DESIGN-gate-roster r5): the stopped list only grows and is never read as empty;
# the list of revoked keys holds exactly the stopped ones; root asks the stopped list, the card, its
# computer, the member and the site for every line and again before a plan is carried out; the gate
# answers nothing without root's word; a card is registered whole or not at all. Each knife must turn
# its own test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# ---- cards.rs: whose card it is
# CG1 a stopped serial comes in
k cards.rs '    if stopped.serial(shown.serial) {' '    if stopped.serial(shown.serial) && false { // knife' \
  cards::tests::one_line_on_the_stopped_list_is_enough
# CG2 a stopped key under another serial comes in
k cards.rs '    if stopped.key(shown.key) {' '    if stopped.key(shown.key) && false { // knife' \
  cards::tests::files_put_back_do_not_bring_a_stopped_one_in
# CG3 a stopped key's plan is carried out
k cards.rs '    if stopped.key(&card.key) {' '    if stopped.key(&card.key) && false { // knife' \
  cards::tests::one_line_on_the_stopped_list_is_enough
# CG4 a stopped computer comes in
k cards.rs '    if stopped.computer(&card.computer) {' '    if stopped.computer(&card.computer) && false { // knife' \
  cards::tests::one_line_on_the_stopped_list_is_enough
# CG5 a stopped member comes in
k cards.rs '    if stopped.member(&tenant, &computer.member) {' '    if stopped.member(&tenant, &computer.member) && false { // knife' \
  cards::tests::one_line_on_the_stopped_list_is_enough
# CG6 another signing key's certificate under the same serial comes in
k cards.rs '    if card.ca != shown.ca {' '    if card.ca != shown.ca && false { // knife' \
  cards::tests::anything_else_shown_is_refused
# CG7 a certificate with another end comes in
k cards.rs '    if card.cert_end != shown.cert_end {' '    if card.cert_end < shown.cert_end { // knife' \
  cards::tests::anything_else_shown_is_refused
# CG8 a computer past its end comes in while its certificate lasts
k cards.rs '    if now >= computer.end {' '    if now >= computer.end && false { // knife' \
  cards::tests::both_ends_hold
# CG9 a member removed from the roster comes in
k cards.rs '    if m_raw.get("revoked").is_some_and(|r| !r.is_null()) {' \
  '    if m_raw.get("revoked").is_some_and(|r| r.is_boolean()) { // knife' \
  cards::tests::the_member_is_asked_every_time
# CG10 the member's role in the roster is not asked
k cards.rs '            && self.roles.iter().any(|r| r.may(op))' \
  '            && (self.roles.iter().any(|r| r.may(op)) || true) // knife' \
  cards::tests::the_card_and_the_member_must_both_allow_it
# CG11 an end moves sooner
k cards.rs '    if has.is_some_and(|h| end < h) {' '    if has.is_some_and(|h| end < h) && false { // knife' \
  cards::tests::an_end_only_moves_later_and_never_past_the_card
# ---- cardcall.rs: root's look at a line
# CG12 any account may ask
k cardcall.rs '    if caller != Some(at.gate_uid) {' '    if caller != Some(at.gate_uid) && caller.is_none() { // knife' \
  cardcall::tests::exactly_two_lines_from_the_gates_account
# CG13 the login link is let through `entry`
k cardcall.rs '                Request::LoginLink | Request::PhpReload | Request::Restart | Request::Backup => {' \
  '                Request::LoginLink => "entry-login-link", Request::PhpReload | Request::Restart | Request::Backup => { // knife' \
  cardcall::tests::what_is_not_on_the_list_is_refused
# CG14 a record of another customer's is taken
k cardcall.rs '    if record_tenant(&rec) == Some(tenant) {' '    if record_tenant(&rec) == Some(tenant) || true { // knife' \
  cardcall::tests::only_the_customers_own_sites
# CG15 a member of some sites reaches the others
k cardcall.rs '    if !who.reaches(&row.site) {' '    if !who.reaches(&row.site) && false { // knife' \
  cardcall::tests::a_member_of_some_sites_reaches_those_only
# CG16 the role is not asked
k cardcall.rs '    if !may {' '    if !may && false { // knife' \
  cardcall::tests::the_smaller_of_both_roles_holds
# CG17 a plan signed with another key than the computer's is carried out
k cardcall.rs '        if key != who.computer.owner {' '        if key != who.computer.owner && false { // knife' \
  cardcall::tests::a_plan_is_looked_at_as_a_line_is
# ---- gate.rs: nothing without root's word
# CG18 an answer that is not root's yes is taken for one
k gate.rs '    let rest = out.strip_prefix(CALL_OK)?.strip_prefix('"'"'\n'"'"')?;' \
  '    let rest = out.strip_prefix(CALL_OK).unwrap_or("\n").strip_prefix('"'"'\n'"'"')?; // knife' \
  gate::tests::nothing_is_answered_without_roots_word
# CG19 a line that is two is told to root
k gate.rs '    (!command.is_empty() && printable(command) && t.len() <= CALL_MAX).then_some(t)' \
  '    (!command.is_empty() && (printable(command) || true) && t.len() <= CALL_MAX).then_some(t) // knife' \
  gate::tests::nothing_is_answered_without_roots_word
# ---- the worker, at its start and under its lock
# CG20 a signed plan of a stopped card is carried out
k site_operation_worker.rs '                let claimed = (at.card)(&card).and_then(|()| claim_plan(at.results, &job.plan_id));' \
  '                let claimed = (at.card)(&card).or(Ok(())).and_then(|()| claim_plan(at.results, &job.plan_id)); // knife' \
  site_operation_worker::tests::a_card_stopped_in_the_queue_carries_nothing_out
# CG21 a stage push of a stopped card is carried out
k site_push_run.rs '    let claimed = (at.card)(&card)' '    let claimed = (at.card)(&card).or(Ok(())) // knife' \
  site_push_run::tests::a_v2_push_of_a_stopped_card_never_reaches_the_host
# CG22 a host that was not told the card goes on
k site_operation_worker.rs '    card.ok_or(cardcall::CARD_STOPPED)' \
  '    if card.is_none() { return Ok(()); } card.ok_or(cardcall::CARD_STOPPED) // knife' \
  site_operation_worker::tests::a_host_not_told_the_card_refuses
# CG23 archiving goes on though the card was stopped while it waited
k site_archive.rs '    let done = match host.still() {' '    let done = match host.still().or(Ok::<(), &str>(())) { // knife' \
  site_archive::tests::a_card_stopped_while_it_waited_archives_nothing
# CG24 removing goes on though the card was stopped while it waited
k site_remove_op.rs '    let done = match host.still() {' '    let done = match host.still().or(Ok::<(), &str>(())) { // knife' \
  site_remove_op::tests::a_card_stopped_while_it_waited_removes_nothing
# ---- cardcheck.rs
# CG25 a binding without a card passes
k cardcheck.rs '    (out, u8::from(bad > 0 || found.is_empty()))' \
  '    (out, u8::from(bad > found.len() || found.is_empty())) // knife' \
  cardcheck::tests::every_binding_needs_its_card
# ---- cardwrite.rs: whole or not at all
# CG26 a key of another card is registered again
k cardwrite.rs '    if key_on_another(at, serial, &cert.key_fp)? {' \
  '    if key_on_another(at, serial, &cert.key_fp)? && false { // knife' \
  cardwrite::tests::what_may_not_be_registered
# CG27 a stopped key is registered again
k cardwrite.rs '    if stopped.serial(serial) || stopped.key(&cert.key_fp) || stopped.computer(&id) {' \
  '    if stopped.serial(serial) || stopped.computer(&id) { // knife' \
  cardwrite::tests::what_may_not_be_registered
# CG28 an extension is carried out twice
k cardwrite.rs '    if c.end != from {' '    if c.end != from && c.end < from { // knife' \
  cardwrite::tests::an_end_moves_once_from_what_it_was
# CG29 a plan that names another member as the one who signs is carried out
k cardcall.rs '    if p.member.as_ref().is_some_and(|m| *m != who.computer.member) {' \
  '    if p.member.as_ref().is_some_and(|m| *m != who.computer.member) && false { // knife' \
  cardcall::tests::a_plan_is_looked_at_as_a_line_is
# ---- afb95's review of 80f2146b98
# CG30 what is written is readable by root alone under a strict umask
k site_operation_worker.rs '    f.set_permissions(std::fs::Permissions::from_mode(mode))?;' \
  '    f.set_permissions(std::fs::Permissions::from_mode(mode & 0o600))?; // knife' \
  cardwrite::tests::what_is_written_can_be_read_by_the_gate_whatever_the_umask
# CG31 an owner file grows past what its readers read
k cardwrite.rs '    if text.len() > proof::OWNER_FILE_MAX {' '    if text.len() > proof::OWNER_FILE_MAX && false { // knife' \
  cardwrite::tests::an_owner_file_is_never_made_too_long_to_read
# CG32 another connection key than the sheet says is registered
k cardwrite.rs '    if cert.key_fp != ask.expect_key {' '    if cert.key_fp != ask.expect_key && false { // knife' \
  cardwrite::tests::what_may_not_be_registered
# CG33 another signing key than the sheet says goes into ca.pub
k cardwrite.rs '    if cert.ca_fp != ask.expect_ca {' '    if cert.ca_fp != ask.expect_ca && false { // knife' \
  cardwrite::tests::what_may_not_be_registered
# CG34 a site is opened though the card was stopped while it waited
k sitecreaterun.rs '    if let Some(Err(word)) = still.map(|s| s()) {' \
  '    if let Some(Err(word)) = still.map(|s| s().or(Ok::<(), &str>(()))) { // knife' \
  sitecreaterun::tests::a_card_stopped_while_it_waited_opens_no_site
# CG35 a site goes live though the card was stopped while it waited
k sitelive.rs '    let go = || match still() {' '    let go = || match still().or(Ok::<(), &str>(())) { // knife' \
  sitelive::tests::golive_runs_holding_the_host_lock
# CG36 a push goes on though the card was stopped while it waited
k site_push_run.rs '    if let Err(code) = host.still() {' '    if let Err(code) = host.still().or(Ok::<(), &str>(())) { // knife' \
  site_push_run::tests::a_card_stopped_while_it_waited_changes_no_site
# CG37 a push is taken back though the card was stopped while it waited
k site_push_run.rs '    if let Err(word) = host.still() {' '    if let Err(word) = host.still().or(Ok::<(), &str>(())) { // knife' \
  site_push_run::tests::a_card_stopped_while_it_waited_changes_no_site
# CG38 a binding others may read or write is taken
k gate.rs '        if !self.kept(&p, false) {' '        if !self.kept(&p, false) && false { // knife' \
  cardcheck::tests::what_would_turn_a_card_away_is_named
# CG39 a run cut short leaves its card without a way on
k cardwrite.rs '    let computer = ask.computer.clone().or(begun.map(|c| c.computer));' \
  '    let computer = ask.computer.clone().or(begun.map(|c| c.computer).filter(|_| false)); // knife' \
  cardwrite::tests::cut_short_it_goes_on_with_the_same_computer
# CG40 another connection key under the same serial comes in
k cards.rs '    if card.key != shown.key {' '    if card.key != shown.key && false { // knife' \
  cards::tests::anything_else_shown_is_refused
# CG41 a card of another customer's computer comes in
k cards.rs '    if computer.customer != customer {' '    if computer.customer != customer && false { // knife' \
  cards::tests::anything_else_shown_is_refused
# ---- 18992's review: stoplist.rs, revokedkeys.rs, ca.pub
# CG42 a list that lost its first line reads as an empty one
k stoplist.rs '        let body = text.strip_prefix(HEAD)?;' '        let body = text.strip_prefix(HEAD).unwrap_or(""); // knife' \
  stoplist::tests::a_list_that_cannot_be_read_is_never_an_empty_one
# CG43 a new stop takes the old ones out
k stoplist.rs '    let mut text = old.text.clone();' '    let mut text = HEAD.to_owned(); // knife' \
  stoplist::tests::it_only_grows
# CG44 ssh keys take the room of a stop
k stoplist.rs '    if text.len() > MAX || (adds_ssh_key && of_ssh_keys > SSH_KEYS_MAX) {' \
  '    if text.len() > MAX || (adds_ssh_key && of_ssh_keys > SSH_KEYS_MAX * 2) { // knife' \
  stoplist::tests::ssh_keys_never_take_the_room_of_a_stop
# CG45 a list that did not read back as written is said to be a stop
k stoplist.rs '    if back.text != text {' '    if back.text != text && false { // knife' \
  stoplist::tests::a_list_that_reads_back_otherwise_is_not_a_stop
# CG46 a list of revoked keys that holds others than the stopped ones takes the name
k revokedkeys.rs '        != want.iter().map(|k| (*k).to_owned()).collect()' \
  '        != want.iter().map(|k| (*k).to_owned()).collect() && false // knife' \
  revokedkeys::tests::a_wrong_one_never_takes_the_name
# CG47 a customer's own key goes into sshd's list
k revokedkeys.rs '        .filter(|r| r.kind == Kind::Key)' '        .filter(|r| matches!(r.kind, Kind::Key | Kind::SshKey)) // knife' \
  revokedkeys::tests::it_holds_exactly_the_connection_keys
# CG48 a signing key commented out counts as there
k cardwrite.rs "        let there = |l: &str| !l.starts_with('#') && key(l) == key(&made.ca_line);" \
  "        let there = |l: &str| key(l.trim_start_matches('#')) == key(&made.ca_line); // knife" \
  cardwrite::tests::a_signing_key_commented_out_is_written_again
# CG49 the same card once more moves the computer's end
k cardwrite.rs '            if again && c.end != ask.end {' '            if again && c.end != ask.end && false { // knife' \
  cardwrite::tests::cut_short_it_goes_on_with_the_same_computer
