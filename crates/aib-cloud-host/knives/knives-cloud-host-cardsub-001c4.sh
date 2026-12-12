#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# CRG / CUR / SUS (001c4 12-12, project rule: host features are subcommands, a sheet only calls them): the card sheet's
# bash moved into card-register --check (one fact per thing the sheet looked at), card-unregister (the
# sheet's undo: the card first, each read back, only what is still as registered) and sudoers-show (what
# sudo reads, the names it skips, cut and cleaned). Each knife must turn its own test red. Run from the
# repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# ---- cardregcheck.rs: card-register --check
# CRG1 a program others may write is trusted (reason: program_writable)
k cardregcheck.rs '                kind && m.uid() == self.uid && m.mode() & 0o022 == 0' \
  '                kind && m.uid() == self.uid && (m.mode() & 0o022 == 0 || true) // knife' \
  cardregcheck::tests::the_program_and_its_folders_are_roots_alone
# CRG2 the folders above the program are not asked (reason: folder_writable)
k cardregcheck.rs '            if !kept(above, true) {' '            if !kept(above, true) && false { // knife' \
  cardregcheck::tests::the_program_and_its_folders_are_roots_alone
# CRG3 a tenant file that reads another tenant is the same (reason: tenant_other)
k cardregcheck.rs '    if trust.ok(&tenant_path, false) && read.as_deref() == Some(want) {' \
  '    if trust.ok(&tenant_path, false) || read.as_deref() == Some(want) { // knife' \
  cardregcheck::tests::the_tenant_reads_as_said_or_not
# CRG4 a tenant file not there is not said absent (reason: tenant_absent)
k cardregcheck.rs '    if not_there(&tenant_path) {' '    if not_there(&tenant_path) && false { // knife' \
  cardregcheck::tests::the_tenant_reads_as_said_or_not
# CRG5 a card file there is said absent (reason: card_there)
k cardregcheck.rs '    let card = if not_there(&card_path) {' '    let card = if not_there(&card_path) || true { // knife' \
  cardregcheck::tests::the_card_and_its_folders
# CRG6 computers/ others may write is trusted (reason: computers_writable)
k cardregcheck.rs '        ("computers", trusted(t.ok(&etc.join("computers"), true))),' \
  '        ("computers", trusted(t.ok(&etc.join("computers"), true) || true)), // knife' \
  cardregcheck::tests::the_card_and_its_folders
# CRG7 cards/ others may write is trusted (reason: cards_writable)
k cardregcheck.rs '        ("cards", trusted(t.ok(&etc.join("cards"), true))),' \
  '        ("cards", trusted(t.ok(&etc.join("cards"), true) || true)), // knife' \
  cardregcheck::tests::the_card_and_its_folders
# CRG8 the serial's row twice is said absent (reason: owners_twice)
k cardregcheck.rs '        [] => "absent",' '        [] | [_, _] => "absent", // knife' \
  cardregcheck::tests::the_owner_row_once_and_as_written
# CRG9 another owner key's row is the same (reason: owners_other_key)
k cardregcheck.rs '        [one] if Some(one) == want => "same",' \
  '        [one] if Some(one) == want || true => "same", // knife' \
  cardregcheck::tests::the_owner_row_once_and_as_written
# CRG10 a binding the gate takes but not 0600 is the same (reason: binding_0400)
k cardregcheck.rs '    if book.look(serial, key) == Bound::Same && m.mode() & 0o7777 == 0o600 {' \
  '    if book.look(serial, key) == Bound::Same && (m.mode() & 0o7777 == 0o600 || true) { // knife' \
  cardregcheck::tests::the_binding_names_the_key_as_the_gate_keeps_it
# CRG11 a binding of another key is only its mode (reason: binding_other_key)
k cardregcheck.rs '    if m.is_file() && raw_line(&bound_path).as_deref() == Some(key) {' \
  '    if m.is_file() || raw_line(&bound_path).as_deref() == Some(key) { // knife' \
  cardregcheck::tests::the_binding_names_the_key_as_the_gate_keeps_it
# CRG12 no binding is said to differ (reason: binding_absent)
k cardregcheck.rs '        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return "absent",' \
  '        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return "differs", // knife' \
  cardregcheck::tests::the_binding_names_the_key_as_the_gate_keeps_it
# CRG13 a signing key commented out in ca.pub is there (reason: ca_commented_out)
k cardregcheck.rs "            .any(|l| want.is_some() && !l.starts_with('#') && ca_key(l) == want)" \
  "            .any(|l| want.is_some() && ca_key(l.trim_start_matches('#')) == want) // knife" \
  cardregcheck::tests::the_signing_key_in_ca_pub
# CRG14 a stopped key is not stopped (reason: stopped_key)
k cardregcheck.rs '    if s.serial(serial) || s.key(&cert.key_fp) || computer || member {' \
  '    if s.serial(serial) || (s.key(&cert.key_fp) && false) || computer || member { // knife' \
  cardregcheck::tests::the_stopped_list_is_asked
# CRG15 a stopped list not read is said no (reason: stopped_unread)
k cardregcheck.rs '        return "unread";' '        return "no"; // knife' \
  cardregcheck::tests::the_stopped_list_is_asked
# CRG16 --check with --apply is taken (reason: the words of the bad line)
k cardregcheck.rs '        (true, true, _) => Split::Bad,' '        (true, true, _) => Split::Check(Vec::new(), None), // knife' \
  cardregcheck::tests::check_takes_card_registers_words_and_never_apply
# ---- cardunregister.rs: card-unregister
# CUR1 a card not there is not card_absent (reason: card_absent)
k cardunregister.rs '        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("card_absent"),' \
  '        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("card_unread"), // knife' \
  cardunregister::tests::what_is_not_as_registered_is_refused
# CUR2 a link in the card's place is not card_unsafe (reason: card_unsafe)
k cardunregister.rs '    if !m.is_file() {' '    if !m.is_file() && false { // knife' \
  cardunregister::tests::what_is_not_as_registered_is_refused
# CUR3 a card with other bytes is taken out (reason: card_changed)
k cardunregister.rs '    if sha256_hex(&bytes) != sha {' '    if sha256_hex(&bytes) != sha && false { // knife' \
  cardunregister::tests::what_is_not_as_registered_is_refused
# CUR4 a computer another card names is taken out (reason: computer_shared)
k cardunregister.rs '        if other.computer == id {' '        if other.computer == id && false { // knife' \
  cardunregister::tests::what_is_not_as_registered_is_refused
# CUR5 a file in cards/ that is not read is passed over (reason: cards_unread)
k cardunregister.rs '        let other = card_of(&cards.join(&name), ANY_SERIAL).ok_or("cards_unread")?;' \
  '        let Some(other) = card_of(&cards.join(&name), ANY_SERIAL) else { continue }; // knife' \
  cardunregister::tests::what_is_not_as_registered_is_refused
# CUR6 a computer file others may write is taken out (reason: computer_unsafe)
k cardunregister.rs '    if !safe || cm.mode() & 0o7777 != 0o644 {' '    if !safe { // knife' \
  cardunregister::tests::what_is_not_as_registered_is_refused
# CUR7 the computer goes first (reason: card_first)
k cardunregister.rs '    let _ = rm(&card);' '    let _ = rm(&comp); let _ = rm(&card); // knife' \
  cardunregister::tests::a_card_as_registered_comes_out_card_first
# CUR8 the card is not read back: a remover's yes is taken (reason: card_read_back)
k cardunregister.rs '    let card_gone = gone(&card);' '    let card_gone = gone(&card) || true; // knife' \
  cardunregister::tests::a_card_that_is_not_removed_leaves_the_computer
# CUR9 the computer is not read back (reason: partial)
k cardunregister.rs '    let computer_gone = gone(&comp);' '    let computer_gone = gone(&comp) || true; // knife' \
  cardunregister::tests::a_computer_that_is_not_removed_is_said_and_not_zero
# CUR10 a computer left behind exits 0 (reason: partial_rc)
k cardunregister.rs '        (true, false) => (format!("UNREGISTERED {what}\n{KEPT}"), 3),' \
  '        (true, false) => (format!("UNREGISTERED {what}\n{KEPT}"), 0), // knife' \
  cardunregister::tests::a_computer_that_is_not_removed_is_said_and_not_zero
# ---- sudoersshow.rs: sudoers-show
# SUS1 a name with a dot is read (reason: dot_skipped)
k sudoersshow.rs "    !name.contains('.') && !name.ends_with('~')" "    !name.ends_with('~') // knife" \
  sudoersshow::tests::what_sudo_reads_and_what_it_skips
# SUS2 a name ending in ~ is read (reason: tilde_skipped)
k sudoersshow.rs "    !name.contains('.') && !name.ends_with('~')" "    !name.contains('.') // knife" \
  sudoersshow::tests::what_sudo_reads_and_what_it_skips
# SUS3 the lines of a skipped file are printed as rules (reason: rules_of_read_files_only)
k sudoersshow.rs '    (line, bytes.filter(|_| reads))' '    (line, bytes) // knife' \
  sudoersshow::tests::what_sudo_reads_and_what_it_skips
# SUS4 no cap on rule lines (reason: cap)
k sudoersshow.rs '            if n_rules >= RULES_MAX {' '            if n_rules >= RULES_MAX && false { // knife' \
  sudoersshow::tests::rules_are_capped_cut_and_cleaned
# SUS5 a long line is not cut (reason: cut_300)
k sudoersshow.rs '    t.truncate(n);' '    t.truncate(n.max(t.len())); // knife' \
  sudoersshow::tests::rules_are_capped_cut_and_cleaned
# SUS6 control characters go out as they are (reason: control_replaced)
k sudoersshow.rs '            if c.is_control() || is_direction_control(c) {' \
  "            if (c.is_control() && c == '\\0') || is_direction_control(c) { // knife" \
  sudoersshow::tests::rules_are_capped_cut_and_cleaned
# SUS7 direction characters go out as they are (reason: direction_replaced)
k sudoersshow.rs '            if c.is_control() || is_direction_control(c) {' \
  '            if c.is_control() || (is_direction_control(c) && false) { // knife' \
  sudoersshow::tests::rules_are_capped_cut_and_cleaned
# SUS8 a comment line is a rule (reason: comment_not_rule)
k sudoersshow.rs '            if is_comment(t) || t.trim().is_empty() {' \
  '            if (is_comment(t) && false) || t.trim().is_empty() { // knife' \
  sudoersshow::tests::a_comment_is_not_a_rule_a_user_id_is
# SUS9 a blank line is a rule (reason: comment_not_rule)
k sudoersshow.rs '            if is_comment(t) || t.trim().is_empty() {' \
  '            if is_comment(t) || (t.trim().is_empty() && false) { // knife' \
  sudoersshow::tests::a_comment_is_not_a_rule_a_user_id_is
# SUS10 only lines that name the user, as 0822f9acae did (reason: every_rule)
k sudoersshow.rs '            if is_comment(t) || t.trim().is_empty() {' \
  '            if is_comment(t) || t.trim().is_empty() || !t.contains(user) { // knife' \
  sudoersshow::tests::an_alias_s_rule_all_s_and_defaults_without_the_name
# SUS11 a %group's rule is left out (reason: group_rule)
k sudoersshow.rs '            if is_comment(t) || t.trim().is_empty() {' \
  "            if is_comment(t) || t.trim().is_empty() || t.starts_with('%') { // knife" \
  sudoersshow::tests::a_group_s_rule_and_the_user_s_groups
# SUS12 ALL's rule is left out (reason: every_rule)
k sudoersshow.rs '            if is_comment(t) || t.trim().is_empty() {' \
  '            if is_comment(t) || t.trim().is_empty() || t.starts_with("ALL ") { // knife' \
  sudoersshow::tests::an_alias_s_rule_all_s_and_defaults_without_the_name
# SUS13 a Defaults line is left out (reason: every_rule)
k sudoersshow.rs '            if is_comment(t) || t.trim().is_empty() {' \
  '            if is_comment(t) || t.trim().is_empty() || t.starts_with("Defaults") { // knife' \
  sudoersshow::tests::an_alias_s_rule_all_s_and_defaults_without_the_name
# SUS14 a line ending in \ does not go on (reason: continued)
k sudoersshow.rs "            while l.ends_with('\\\\') && i < lines.len() {" \
  "            while l.ends_with('\\\\') && i < lines.len() && false { // knife" \
  sudoersshow::tests::a_line_ending_in_a_backslash_goes_on
# SUS15 a comment ending in \ swallows the next rule (reason: continued)
k sudoersshow.rs '        if !is_comment(l.trim_start()) {' \
  '        if !is_comment(l.trim_start()) || true { // knife' \
  sudoersshow::tests::a_line_ending_in_a_backslash_goes_on
# SUS16 the primary group is not named (reason: groups_line)
k sudoersshow.rs '            .find(|r| r.get(2) == Some(&gid))' \
  '            .find(|r| r.get(2) == Some(&gid) && false) // knife' \
  sudoersshow::tests::a_group_s_rule_and_the_user_s_groups
# SUS17 a member is found inside a longer name (reason: groups_line)
k sudoersshow.rs "                .is_some_and(|m| m.split(',').any(|m| m.trim() == user))" \
  '                .is_some_and(|m| m.contains(user)) // knife' \
  sudoersshow::tests::a_group_s_rule_and_the_user_s_groups
# SUS18 the groups line is not printed (reason: groups_line)
k sudoersshow.rs '    format!("{includes}{names_out}{rules}{groups}{ns}")' \
  '    format!("{includes}{names_out}{rules}{ns}{}", &groups[..0]) // knife' \
  sudoersshow::tests::a_group_s_rule_and_the_user_s_groups
# ---- cardunregister.rs: apply_locked (afb95 N1)
# CUR11 the lock is not taken: what changed since the plan is not seen under it (reason: looked_under_lock)
k cardunregister.rs '    lock().map_err(|w| format!("refused: {w}"))?;' \
  '    if false { lock().map_err(|w| format!("refused: {w}"))?; } // knife' \
  cardunregister::tests::apply_looks_again_under_the_lock
# CUR12 a refusal keeps the lock (reason: released_when_refused)
k cardunregister.rs '    let released = release();' \
  '    let released = if end.is_ok() { release() } else { Ok(()) }; // knife' \
  cardunregister::tests::apply_looks_again_under_the_lock
# ---- sudoersshow.rs: r26b (afb95 L1, N1)
# SUS19 a cut rule is not marked (reason: cut_marked; r26d: clean's own cut is asserted first as cut_300, so SUS5 and SUS19 differ)
k sudoersshow.rs '    if t.len() < n {' '    if t.len() < n && false { // knife' \
  sudoersshow::tests::rules_are_capped_cut_and_cleaned
# SUS20 the uid is not the passwd's uid field (reason: groups_line)
k sudoersshow.rs '    let (uid, gid) = (field(2), field(3));' '    let (uid, gid) = (field(3), field(3)); // knife' \
  sudoersshow::tests::a_group_s_rule_and_the_user_s_groups
# SUS21 a cut nsswitch line is not marked (reason: nsswitch_cut_marked; afb95 r26c N2)
k sudoersshow.rs '                .map(|l| format!("nsswitch {}\n", clean_said(l.trim())))' \
  '                .map(|l| format!("nsswitch {}\n", clean(l.trim()))) // knife' \
  sudoersshow::tests::the_nsswitch_line
