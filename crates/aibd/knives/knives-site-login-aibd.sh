#!/usr/bin/env bash
# aib-knives: os=any
# SL1–SL37 (12-11, SPEC-site-login-card r7 §5; afb95 REVIEW-plan-site-login-card-impl C1–C6): the aibd
# half of the login card. The token is 43 of 62 letters from bytes below 248 and the host gets the hash
# of its text; a login is WordPress's shape; the window says the fixed words first; a body never carries
# a hash; the last ten logins hold nothing else; the signed bytes are the host's v3 text and the key
# signs them for this operation only; the plan's word is written once; the ticket is bound to the plan;
# the link comes after the signature and a succeeded operation only, once, no-store, never logged; the
# acts are the built-in page's only. Each, broken, turns its own test red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
# SL1 (C5) a byte of 248 is taken: 'A' comes out likelier (red on login_token_alphabet)
kl crates/aibd/src/site_login.rs '            if b < BYTE_BELOW {' '            if b <= BYTE_BELOW {' site_login::tests::a_token_is_43_letters_each_byte_below_248
# SL2 the hash is of something else than the token's text (red on login_hash_of_text)
kl crates/aibd/src/site_login.rs '    let d = sha2::Sha256::digest(token.as_bytes());' '    let d = sha2::Sha256::digest(format!("{token}\n").as_bytes());' site_login::tests::the_hash_is_of_the_token_s_text
# SL3 a login with a space goes into the plan line (red on login_field_shape)
kl crates/aibd/src/site_login.rs "            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'@' | b'-'))" "            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'@' | b'-' | b' '))" site_login::tests::a_login_is_wordpress_s_shape_only
# SL4 the site's display name comes first in the window (red on login_window_name_first)
kl crates/aibd/src/site_login.rs '    crate::owner_ok::fixed_then_cut(&["登入網站後台", &site, &who], name.trim(), NAME_MAX)' '    crate::owner_ok::fixed_then_cut(&[name.trim(), "登入網站後台", &site, &who], "", NAME_MAX)' site_login::tests::the_window_says_the_fixed_words_first_and_cuts_only_the_name
# SL5 the open body takes a hash (red on login_hash_from_body)
kl crates/aibd/src/site_login.rs '    pub ticket: Option<String>,' '    pub ticket: Option<String>, pub token_sha256: Option<String>,' site_login::tests::bodies_carry_no_hash_token_or_link
# SL6 a row of any shape is kept: a link lands in the file (red on login_recent_kept)
kl crates/aibd/src/site_login.rs '        if !row.ok_shape() {' '        if false {' site_login::tests::each_site_keeps_its_newest_ten_and_nothing_else
# SL7 eleven are kept (red on login_recent_kept)
kl crates/aibd/src/site_login.rs 'pub const RECENT_MAX: usize = 10;' 'pub const RECENT_MAX: usize = 11;' site_login::tests::each_site_keeps_its_newest_ten_and_nothing_else
# SL8 the signed bytes are not the host's order (red on login_payload_v3)
kl crates/aibd/src/site_login.rs 'token_sha256 {}\nlogin {}' 'login {}\ntoken_sha256 {}' site_login::tests::the_gate_s_answer_is_read_strictly_and_signed_as_the_host_signs_it
# SL9 any v3 text is a login plan to the key (red on login_payload_v3)
kl crates/aibd/src/site_login.rs 'l.nth(2) == Some(ACTION.as_bytes()) && ' '' site_login::tests::the_gate_s_answer_is_read_strictly_and_signed_as_the_host_signs_it
# SL10 the key signs a login plan for the site operation's window too (red on login_signed_elsewhere)
kl crates/aibd/src/owner_ok.rs '        || (operation == crate::site_login::OP && crate::site_login::signs_login(msg))' '        || crate::site_login::signs_login(msg)' site_login::tests::the_gate_s_answer_is_read_strictly_and_signed_as_the_host_signs_it
# SL11 the plan's word is written a second time (red on login_plan_elsewhere)
kl crates/aibd/src/site_login.rs 'const V3: &str = "ez2-site-op-v3";' 'const V3: &str = "ez2-site-op-v3"; pub const AGAIN: &str = "login-link";' site_login::tests::only_one_place_in_aibd_writes_the_login_plan
# SL12 the ticket is not bound to the plan (red on login_params_unbound)
kl crates/aibd/src/site_login.rs '            "plan_id": k.plan.plan_id,' '' site_login::tests::the_ticket_is_bound_to_the_plan_the_site_and_the_login
# SL13 the plan is applied without the owner's approved signature (red on login_plan_without_ticket)
kl crates/aibd/src/site_login.rs '    let Some(der) = crate::owner_ok::approved_signed_for(ticket, &a) else {' '    let Some(der) = Some(a.params.clone()).filter(|_| !ticket.is_empty()) else {' site_login::tests::the_link_comes_after_the_signature_and_the_end_only
# SL14 (C6) a failed operation gives the link (red on login_before_finger)
kl crates/aibd/src/site_login.rs '            "succeeded" => return Ok(()),' '            "succeeded" | "failed" => return Ok(()),' site_login::tests::the_link_comes_after_the_signature_and_the_end_only
# SL15 the link may be cached (red on login_cached)
kl crates/aibd/src/site_login.rs '        [(header::CACHE_CONTROL, "no-store")],' '        [(header::CACHE_CONTROL, "private")],' site_login::tests::the_link_comes_after_the_signature_and_the_end_only
# SL16 (C1) the link is logged (red on login_url_logged)
kl crates/aibd/src/site_login.rs '    let url = format!("https://{}/?ez2_otl={}", k.domain, k.token);' '    let url = format!("https://{}/?ez2_otl={}", k.domain, k.token); tracing::info!(%url);' site_login::tests::the_link_comes_after_the_signature_and_the_end_only
# SL17 (C3) the plan's domain is not compared with the card's own (red on login_domain_not_own)
kl crates/aibd/src/site_login.rs '        && plan.domain == domain' '        && !domain.is_empty()' site_login::tests::the_link_comes_after_the_signature_and_the_end_only
# SL18 (C4) a token past its time is still handed out (red on login_cached)
kl crates/aibd/src/site_login.rs '    g.retain(|x| x.until > now);' '    g.retain(|x| x.until >= now);' site_login::tests::a_kept_token_is_taken_once_and_dropped_at_its_time
# SL19 (C2) a user folder page or a carried pairing uses the acts (red on login_not_page_only)
kl crates/aibd/src/seat_input.rs '            if held_as_user_page(&page).await || page.carried /* login card: page only */ {' '            if false /* login card: page only */ {' site_login::tests::the_acts_are_the_built_in_page_s_only
# SL20 the host's list may name one login twice (red on login_field_shape)
kl crates/aibd/src/site_card_read.rs '        if !crate::site_login::login_ok(login) || list.iter().any(|(a, _)| a == login) {' '        if !crate::site_login::login_ok(login) {' site_login::tests::administrators_are_read_strictly_and_their_names_cleaned
# SL21 the gate's login line loses its @ (red on login_field_shape)
kl crates/aibd/src/ez2_host.rs "                        || (login && matches!(c, '@'))" "                        || (login && matches!(c, '#'))" site_login::tests::administrators_are_read_strictly_and_their_names_cleaned
# SL22 a customer whose signed plans are not open yet reads as some other no (red on login_closed_word)
kl crates/aibd/src/site_login.rs '        "ops_closed" | "not_open_yet" => "login_closed",' '        "ops_closed" => "login_closed",' site_login::tests::the_domain_is_the_card_s_own_and_a_stopped_site_is_refused
# SL23 (afb95 REVIEW M1) a work seat opened before the first login reads the last ten logins (red on login_recent_readable)
kl crates/aibd/src/seats.rs '    crate::site_login::RECENT_FILE,' '    "site-login-recent.old",' site_login::tests::each_site_keeps_its_newest_ten_and_nothing_else
# SL24 (afb95 REVIEW L1) a ticket not answered yet drops the token (red on login_token_dropped_pending, a behaviour test now)
kl crates/aibd/src/site_login.rs '    if pending {' '    if false && pending {' site_login::tests::a_pending_ticket_leaves_the_token_kept
# SL25 (afb95 Q2, the other way) the key refuses the login plan it should sign (red on login_signing_refused)
kl crates/aibd/src/owner_ok.rs '        || (operation == crate::site_login::OP && crate::site_login::signs_login(msg))' '        || (operation == crate::site_op_web::OP && crate::site_login::signs_login(msg))' site_login::tests::the_gate_s_answer_is_read_strictly_and_signed_as_the_host_signs_it
# SL26 (afb95 SL24 L1) the second send does not hand in the ticket's own state (red on login_pending_not_handed_in)
kl crates/aibd/src/site_login.rs '        pending(ticket, by),' '        false && pending(ticket, by),' site_login::tests::the_link_comes_after_the_signature_and_the_end_only
# SL27 (aeb5c SL24 M1) a ticket still waiting is told the link was given (red on login_pending_wrong_answer)
kl crates/aibd/src/site_login.rs '        Err(NotTaken::Pending) => return crate::repos::not_approved(),' '        Err(NotTaken::Pending) => return web::refuse("login_given"),' site_login::tests::the_link_comes_after_the_signature_and_the_end_only
# SL28 (18992 12-12) the list is read from another answer than the host gives (red on login_admins_fixture)
kl crates/aib-cloud/src/entryline.rs 'pub const ADMINS_OK: &str = "admins ok";' 'pub const ADMINS_OK: &str = "admins";' site_login::tests::administrators_are_read_strictly_and_their_names_cleaned
# SL29 more administrators than the host lists are read (red on login_fifty_one)
kl crates/aibd/src/site_card_read.rs '        .filter(|n| *n <= el::ADMINS_MAX)' '        .filter(|n| *n <= el::ADMINS_MAX + 1)' site_login::tests::administrators_are_read_strictly_and_their_names_cleaned
# SL30 the host's own no is read as a list (red on login_admins_unavailable)
kl crates/aibd/src/site_login.rs '        Read::No { code, .. } => return Err(code),' '        Read::No { code, .. } => return if code.is_empty() { Err(code) } else { Ok(Listed { admins: Vec::new(), more: false }) },' site_login::tests::administrators_are_read_strictly_and_their_names_cleaned
# SL31 (5b560 12-12, the two halves joined) the plan is asked for in another order than the host reads (red on joined_plan_line)
kl crates/aibd/src/site_login.rs '        .then(|| format!("site-plan {ACTION} {code} {} {login}", token_sha256(token)))' '        .then(|| format!("site-plan {ACTION} {code} {login} {}", token_sha256(token)))' site_login::tests::one_click_is_said_and_heard_as_the_host_says_and_hears_it
# SL32 the proof goes in a line the host has no word for (red on joined_apply_line)
kl crates/aibd/src/site_login.rs '    format!("site-apply {proof}")' '    format!("site-op-apply {proof}")' site_login::tests::one_click_is_said_and_heard_as_the_host_says_and_hears_it
# SL33 a login with capitals is lost on the way back (red on joined_plan)
kl crates/aibd/src/ez2_host.rs '                        || (named && c.is_ascii_uppercase())' '                        || (named && !login && c.is_ascii_uppercase())' site_login::tests::one_click_is_said_and_heard_as_the_host_says_and_hears_it
# SL34 (aeb5c 12-12 L2) the host's "there are more" is dropped on reading (red on login_more_not_said)
kl crates/aibd/src/site_card_read.rs '        ["", n, "cut=yes"] => (n, true),' '        ["", n, "cut=yes"] => (n, false),' site_login::tests::a_list_that_was_cut_says_so_and_calls_nobody_no_administrator
# SL35 the page is not told there are more (red on login_more_not_said)
kl crates/aibd/src/site_login.rs '"last": last, "more": self.more})' '"last": last, "more": self.more && false})' site_login::tests::a_list_that_was_cut_says_so_and_calls_nobody_no_administrator
# SL36 a login not in a cut list is called no administrator (red on login_cut_not_admin)
kl crates/aibd/src/site_login.rs '        let no = if self.more { "not_listed" } else { "not_admin" };' '        let no = if false && self.more { "not_listed" } else { "not_admin" };' site_login::tests::a_list_that_was_cut_says_so_and_calls_nobody_no_administrator
# SL37 a login not in a whole list is only called not listed (red on login_whole_not_listed)
kl crates/aibd/src/site_login.rs '        let no = if self.more { "not_listed" } else { "not_admin" };' '        let no = if true || self.more { "not_listed" } else { "not_admin" };' site_login::tests::a_list_that_was_cut_says_so_and_calls_nobody_no_administrator
