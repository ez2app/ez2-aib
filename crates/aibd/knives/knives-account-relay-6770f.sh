#!/usr/bin/env bash
# aib-knives: os=unix   # the folder, link and delete tests are cfg(unix)
# AR1–AR31, CK1–CK4, AS1, AK1–AK4 (6770f IFACE-account-relay r1; 3e53b PRE-READ-multi-account r1 r2 A1–A5): an account
# folder opens a seat only with the first account's guard files, a key is taken once and only for
# its own ask, a seat relays at most once in ten minutes, an account in use is not removed, deleting
# never follows a link out, a full account is skipped, the login is never a guard file, accounts are
# changed from the built-in page of this pairing only, a running seat is relayed only with its
# handoff read back and never when dgrs (A6), a secret over the store's limit is refused.
# Each, broken, turns its own test red.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ar() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" --expect-fail "account_relay::tests::$3" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::$3"; }
# AR1 (A1) an account folder whose guard files are not the first account's opens a seat
ar '    if g != Guard::Ok {' '    if g != Guard::Ok && false { // knife' an_account_folder_whose_guard_is_not_the_first_accounts_opens_no_seat
# AR2 (A2) the key is sent again with the ticket
ar '        ("oauth", None, _) | ("api_key", None, Some(_)) | ("api_key", Some(_), None) => Some(ask),' '        ("oauth", None, _) | ("api_key", None, Some(_)) | ("api_key", Some(_), _) => Some(ask), // knife' acct_add_takes_a_key_once_and_never_with_a_ticket
# AR3 (A3) a held key is handed to another ask
ar '    (v.ask == *ask).then_some(v.key)' '    (v.ask == *ask || v.at > 0).then_some(v.key) // knife' acct_add_takes_a_key_once_and_never_with_a_ticket
# AR4 (A4) a second relay inside ten minutes
ar '        .is_none_or(|at| now.saturating_sub(*at) >= RELAY_EVERY_S)' '        .is_none_or(|at| now.saturating_sub(*at) >= RELAY_EVERY_S - 1) // knife' a_seat_relays_at_most_once_in_ten_minutes
# AR5 (A5) an account a live seat uses is removed
ar '        .filter(|s| book.seats.get(*s).is_some_and(|x| x == id))' '        .filter(|s| book.seats.get(*s).is_some_and(|x| x == id) && false) // knife' an_account_a_live_seat_uses_is_not_removed
# AR6 deleting an account folder that is a link deletes through it
ar '        Ok(m) if is_link(&m) => Err(std::io::Error::other("a link")),' '        Ok(m) if is_link(&m) && false => Err(std::io::Error::other("a link")), // knife' deleting_an_account_never_follows_its_links_out
# AR7 a new seat takes an account at its limit
ar '        if let Some(id) = order.iter().find(|id| !self.full(id, now)) {' '        if let Some(id) = order.iter().find(|id| !self.full(id, now) || now > 0) { // knife' a_new_seat_takes_the_first_account_in_order_that_is_not_full
# AR8 an account under its limit is taken as full
ar '            w["used_pct"].as_f64().is_some_and(|p| p >= 100.0)' '            w["used_pct"].as_f64().is_some_and(|p| p >= 50.0) // knife' a_quota_at_its_limit_is_told_with_when_it_frees
# AR9 (M1) the login file is linked as a guard file
ar '            "settings.json",' '            ".credentials.json", // knife' every_family_lists_its_settings_and_never_a_login
# AR10 (共通) a user folder page or a carried pairing changes accounts
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            let accounts_not_from_this_page = held_as_user_page(&page).await || page.carried;' \
  '            let accounts_not_from_this_page = held_as_user_page(&page).await || page.carried && false; // knife' \
  --expect-fail seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only
# AR11 (A6) a seat is stopped for the next account with no handoff read back
ar '    if !handoff_ok {' '    if !handoff_ok && false { // knife' a_seat_is_stopped_for_the_next_account_only_with_its_handoff_read_back
# AR12 a dgrs seat is started again where a dgrs seat takes no input (9ad07 pv22b B: was "without the owner")
ar '    if dgrs_off {' '    if dgrs_off && false { // knife' a_seat_is_stopped_for_the_next_account_only_with_its_handoff_read_back
# AR13 a seat whose own account freed is still relayed (the relay pass never ends)
ar '    seat_known && own_full' '    seat_known || own_full // knife' a_seat_whose_own_account_freed_or_that_is_gone_stops_waiting
# AR14 the family's row is shown on every account while the plugin is on
ar $'    if !on {\n        for b in' $'    if !on || true { // knife\n        for b in' an_account_a_live_seat_uses_is_not_removed
# AR15 (L1) a seat holding or queued for a test machine is stopped
ar '    if lease {' '    if lease && false { // knife' a_seat_with_a_machine_a_receipt_or_a_background_command_is_not_stopped
# AR16 (L1) a seat with a receipt run in flight is stopped
ar '    if receipts {' '    if receipts && false { // knife' a_seat_with_a_machine_a_receipt_or_a_background_command_is_not_stopped
# AR17 (L1) a process tree that could not be read is taken as idle
ar '        None => Some("procs_unread"),' '        None => None, // knife' a_seat_with_a_machine_a_receipt_or_a_background_command_is_not_stopped
# AR18 (L1) a background command under the seat's shell is not counted
ar '            if under_shell && !sh {' '            if under_shell && !sh && false { // knife' a_seat_with_a_machine_a_receipt_or_a_background_command_is_not_stopped
# AR19 (N1) an id aibd would not give names a folder
ar '            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())' '            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b > 0) // knife' an_account_id_aibd_would_not_give_names_no_folder
# AR20 (L1) only the first queued owner is seen
python3 -I scripts/knife.py crates/aib-lease/src/hosts.rs \
  '        q.iter().filter_map(|e| s(e, "owner")).collect()' \
  '        q.iter().filter_map(|e| s(e, "owner")).take(1).collect() // knife' \
  --expect-fail account_relay::tests::a_seat_with_a_machine_a_receipt_or_a_background_command_is_not_stopped \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_with_a_machine_a_receipt_or_a_background_command_is_not_stopped
# CK1 (M2) a key of another family is kept for a Claude account
ar '        "claude" => key.starts_with("sk-ant-") && (20..=300).contains(&key.len()) && printable,' '        "claude" => key.starts_with("sk-") && (20..=300).contains(&key.len()) && printable, // knife' a_claude_key_seat_gets_aibds_helper_in_its_one_settings_and_never_the_key
# CK2 (M2) a second --settings is accepted beside the seat's own
ar '        _two_or_none => false,' '        _two_or_none => true, // knife' a_claude_key_seat_gets_aibds_helper_in_its_one_settings_and_never_the_key
# CK3 (M2) a helper path that is not one quoted word is used
ar '    let word = |p: &Path, t: &str| p.is_absolute() && !t.contains(bad);' '    let word = |p: &Path, t: &str| p.is_absolute() && (!t.contains(bad) || !t.is_empty()); // knife' a_claude_key_seat_gets_aibds_helper_in_its_one_settings_and_never_the_key
# CK4 (M2) settings that are not a JSON object are folded into
ar '                .filter(Value::is_object)' '                .filter(|v| v.is_object() || v.is_array()) // knife' a_claude_key_seat_gets_aibds_helper_in_its_one_settings_and_never_the_key
# AS1 (M2) a secret over the store's limit is kept
python3 -I scripts/knife.py crates/aib-sys/src/credstore.rs \
  '    !value.is_empty() && value.len() <= VALUE_MAX' \
  '    !value.is_empty() && value.len() <= VALUE_MAX + 1 // knife' \
  --expect-fail credstore::tests::an_empty_or_too_long_secret_is_not_kept \
  -- cargo test -p aib-sys --locked --lib credstore::tests::an_empty_or_too_long_secret_is_not_kept
# AR21 (f163c AUDIT-empty-finger #5; ebab8 #8) the kept order is taken as another order
ar '    book.ordered(family_name) == ids' '    book.ordered(family_name) == ids && false // knife' an_account_a_live_seat_uses_is_not_removed
# AR22 (#5) the same order again still shows the card and asks the fingerprint
ar '    if same_order(&book, &provider, &ids) {' '    if same_order(&book, &provider, &ids) && false { // knife' an_account_a_live_seat_uses_is_not_removed
# AR23 (Andy 11-28 09:1x) acct_browser takes a browser that is not listed
ar '    if browser.as_deref().is_some_and(|b| !browser_ok(b)) {' '    if browser.as_deref().is_some_and(|b| !browser_ok(b)) && false { // knife' each_account_keeps_its_own_browser_and_it_goes_first
# AR24 the page's choice goes before the account's own browser
ar '    account.or(asked)' '    asked.or(account) // knife' each_account_keeps_its_own_browser_and_it_goes_first
# AR25 a browser is kept for an account that is not in the book
ar '    family(fam).is_some() && book.ordered(fam).iter().any(|x| x == id)' '    family(fam).is_some() && !book.ordered(fam).is_empty() && !id.is_empty() // knife' each_account_keeps_its_own_browser_and_it_goes_first
# AR26 the list does not say an account's browser
ar '                    "browser": book.browsers.get(id.as_str()),' '                    "browser": Value::Null, // knife' each_account_keeps_its_own_browser_and_it_goes_first
# AR27 acct_add keeps a browser that is not listed
ar '            Some(v) => Some(v?).filter(|b| browser_ok(b)),' '            Some(v) => Some(v?), // knife' each_account_keeps_its_own_browser_and_it_goes_first
# AR28 a user folder page or a carried pairing sets an account's browser
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            let browser_not_from_this_page = held_as_user_page(&page).await || page.carried;' \
  '            let browser_not_from_this_page = held_as_user_page(&page).await || page.carried && false; // knife' \
  --expect-fail seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only
# AR29 (fc7f9 09:44) acct_label takes a name label_ok refuses
ar '    let label = label_ok(o.get("label")?.as_str()?)?;' '    let label = o.get("label")?.as_str()?.to_owned(); // knife' an_account_is_renamed_and_the_first_one_too
# AR30 the first account's new name is not kept
ar '        book.first_labels.insert(id.to_owned(), label.to_owned());' '        book.first_labels.insert(id.to_owned(), label[..0].to_owned()); // knife' an_account_is_renamed_and_the_first_one_too
# AR31 a user folder page or a carried pairing renames an account
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            let label_not_from_this_page = held_as_user_page(&page).await || page.carried;' \
  '            let label_not_from_this_page = held_as_user_page(&page).await || page.carried && false; // knife' \
  --expect-fail seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only
# N2a (f163c REVIEW-chain 1b78) a name with a zero-width character is taken
ar '    crate::allowlist::is_invisible_format(c) || matches!(' '    false && crate::allowlist::is_invisible_format(c) || false && matches!(' names_that_look_alike_are_refused_and_the_card_shows_which_one
# N2b two accounts of one family may share a name
ar '        Some(other.as_str()) != id && book.label(other).to_lowercase() == label.to_lowercase()' '        Some(other.as_str()) != id && book.label(other).to_lowercase() == label.to_lowercase() && false // knife' names_that_look_alike_are_refused_and_the_card_shows_which_one
# N2c the delete card shows no end of the key or id
ar '    s.chars().skip(n.saturating_sub(4)).collect()' '    s.chars().skip(n).collect() // knife' names_that_look_alike_are_refused_and_the_card_shows_which_one
# r4 N7 (f163c REVIEW-chain-r4) `Work` and `work` taken as two names
ar '        Some(other.as_str()) != id && book.label(other).to_lowercase() == label.to_lowercase()' '        Some(other.as_str()) != id && book.label(other) == label // knife' names_that_look_alike_are_refused_and_the_card_shows_which_one
# AR-H1 a host seat (or one whose mode is not read) is stopped for the next account (3e53b 11-29)
ar '        Some(why) => Err(why.as_str()),' '        Some(_) => Ok(false), // knife' a_host_seat_is_not_stopped_for_the_next_account
# AR-H2 the relay does not ask the mode before it looks for the handoff
ar '        let dgrs = relay_mode(meta)?;' '        let dgrs = relay_mode(meta).unwrap_or(false); // knife (relay_mode stays used: -D warnings)' only_a_judged_seat_is_stopped_for_the_next_account
# AR-H3 a dgrs seat judged as any other (the judge forgets what relay_mode said)
ar '                self.dgrs && !dgrs_on,' '                self.dgrs && !dgrs_on && false, // knife' only_a_judged_seat_is_stopped_for_the_next_account
# AR-H4 a seat whose own account freed is still let through by the judge
ar '            from.as_deref().is_some_and(|a| book.full(a, now)),' '            from.as_deref().is_some_and(|a| book.full(a, now) || true), // knife' only_a_judged_seat_is_stopped_for_the_next_account
# AK1-AK4 (6770f 12-05, c2f0b CHECK-cargo-audit-3): an API key in memory is wiped when dropped, never printed, and its
# login line is made at its final size. (That Drop calls the wipe is one line and has no test of its own: freed memory
# cannot be read back without unsafe code.)
# AK1 the wipe leaves the key's bytes
ar '    bytes.zeroize();' '    bytes.zeroize(); bytes.fill(b'"'"'k'"'"'); // knife' an_api_key_is_wiped_not_copied_and_never_printed
# AK2 Debug prints the key
ar '        write!(f, "ApiKey({} bytes)", self.0.len())' '        write!(f, "ApiKey({} bytes: {})", self.0.len(), &**self) // knife' an_api_key_is_wiped_not_copied_and_never_printed
# AK3 the login line outgrows its buffer (a copy of the key stays in the old one)
ar '    let mut line = Vec::with_capacity(key.len() + 1);' '    let mut line = Vec::with_capacity(key.len()); // knife' an_api_key_is_wiped_not_copied_and_never_printed
# AK4 the key is copied out of the request value, a copy stays behind (c2f0b L2)
ar '    let key = match o.get_mut("key").map(Value::take) {' '    let key = match o.get_mut("key").map(|v| v.clone()) { // knife' an_api_key_is_wiped_not_copied_and_never_printed
echo "account-relay knives: 48/48 bite"
