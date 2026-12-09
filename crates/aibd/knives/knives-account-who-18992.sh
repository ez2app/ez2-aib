#!/usr/bin/env bash
# aib-knives: os=unix
# AWK1–AWK14 (18992 12-09; r9-3 帳號卡, afb95 OPINION-login-hover-account-card-afb95-1209 C1–C8 and its
# knife list): who each provider is logged in as, masked, its plan word; nothing else of the login files
# kept or answered; the built-in page of this pairing only. Each, broken, turns its own test red.
# os=unix: AWK2 is a symlink and the route test is unix (Windows not_yet_windows_verified).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
aw() { python3 -I scripts/knife.py crates/aibd/src/account_who.rs "$2" "$3" \
  --expect-fail "account_who::tests::$1" \
  -- cargo test -p aibd --locked --lib "account_who::tests::$1"; }
ar() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
  --expect-fail the_built_in_page_gets_the_logins_masked_and_no_other_page_does \
  -- cargo test -p aibd --locked --test account_who the_built_in_page_gets_the_logins_masked_and_no_other_page_does; }
# AWK1 an access token parsed beside the id token (C3; reason: more_than_id_token)
aw only_the_id_token_is_parsed_of_codex_auth '    id_token: Option<String>,' '    #[serde(alias = "access_token")] id_token: Option<String>,'
# AWK2 a link followed (C3; reason: link_read)
aw a_link_or_a_file_too_big_is_not_read '    let mut f = crate::send_back::open_nofollow(p).ok()?;' '    let mut f = std::fs::File::open(p).ok()?;'
# AWK3 a file over its size read (C3; reason: big_read). Cut where auth.json's limit is given: read_plain checks the size
# twice (the handle's length, then the bytes read back), so either check alone broken is caught by the other (lin 12-09)
aw a_link_or_a_file_too_big_is_not_read '    let Some(buf) = read_plain(auth_json, AUTH_MAX) else {' '    let Some(buf) = read_plain(auth_json, AUTH_MAX * 4) else {'
# AWK4 a payload over its size read (C5; reason: big_payload_read)
aw a_link_or_a_file_too_big_is_not_read '    let fits = mid.len() <= PAYLOAD_MAX * 4 / 3;' '    let fits = mid.len() <= PAYLOAD_MAX * 40 / 3;'
# AWK5 the header decoded instead of the payload (C4; reason: email_not_read)
aw codex_is_read_from_its_id_token_payload_only "    let mid = token.split('.').nth(1)?;" "    let mid = token.split('.').nth(0)?;"
# AWK6 the last character before @ shown (C6; reason: mask_shape)
aw an_email_is_masked_to_two_characters_and_the_domain '    Some(format!("{head}***@{}", domain.to_ascii_lowercase()))' "    Some(format!(\"{head}***{}@{}\", local.chars().last().unwrap_or('x'), domain.to_ascii_lowercase()))"
# AWK7 a short name shows 2 (C6; reason: short_name_two)
aw an_email_is_masked_to_two_characters_and_the_domain '    let shown = usize::from(n >= 2) + usize::from(n >= 4);' '    let shown = usize::from(n >= 2) + usize::from(n >= 3);'
# AWK14 a one-letter name shown whole (9ad07 N1; reason: one_letter_shown)
aw an_email_is_masked_to_two_characters_and_the_domain '    let shown = usize::from(n >= 2) + usize::from(n >= 4);' '    let shown = usize::from(n >= 1) + usize::from(n >= 4);'
# AWK8 the email answered whole (C6; reason: claude_leaked)
aw claude_is_read_from_its_oauth_account_only '    let email_masked = email.and_then(mask_email);' '    let email_masked = email.map(str::to_owned).or(email.and_then(mask_email));'
# AWK9 a plan word of another shape answered (C5; reason: plan_shape_taken)
aw claude_is_read_from_its_oauth_account_only '    let plan = plan.filter(|p| word_ok(p));' '    let plan = plan.filter(|p| word_ok(p) || !p.is_empty());'
# AWK10 claude's plan from another field (reason: plan_not_read)
aw claude_is_read_from_its_oauth_account_only '    #[serde(rename = "organizationType")]' '    #[serde(rename = "billingType")]'
# AWK11 an answer kept past the minute (C7; reason: kept_past_minute)
aw the_files_the_answer_and_the_minute '    (now.saturating_duration_since(*at) < Duration::from_secs(CACHE_SECS)).then(|| v.clone())' '    (now.saturating_duration_since(*at) <= Duration::from_secs(CACHE_SECS)).then(|| v.clone())'
# AWK12 a user folder page reads the logins (C7; reason: user_page_reached)
ar '            if who_from_user_page {' '            if who_from_user_page && false {'
# AWK13 a carried pairing reads the logins (C7; reason: carried_reached)
ar '            if who_from_carried {' '            if who_from_carried && false {'
echo "knives-account-who: 全咬"
