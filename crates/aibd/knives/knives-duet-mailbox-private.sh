#!/usr/bin/env bash
# aib-knives: os=unix
# The GitHub mailbox's two conditions (Andy 12-22, crates/aibd/src/duet_mailbox.rs, the plugin
# page's health check in bot/health.rs and its shared item in bot/connect.rs): with no login named
# in `authors` nothing is sent and no reply counts; a repository GitHub does not say is private (or
# that cannot be looked at) is neither written nor read; both are said on the page.
# Each rule broken turns its test red. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# BMX1 (an empty authors list lets anyone answer as the bot)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  '        self.authors.iter().any(|a| a.eq_ignore_ascii_case(login))' \
  '        self.authors.is_empty() || self.authors.iter().any(|a| a.eq_ignore_ascii_case(login))' \
  --expect-fail 'duet_mailbox::tests::with_no_login_named_nothing_goes_and_no_reply_counts' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::with_no_login_named_nothing_goes_and_no_reply_counts'
# BMX2 (a mailbox with no authors still sends)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  '        return Err(NO_AUTHORS);' \
  '        let _ = NO_AUTHORS;' \
  --expect-fail 'duet_mailbox::tests::with_no_login_named_nothing_goes_and_no_reply_counts' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::with_no_login_named_nothing_goes_and_no_reply_counts'
# BMX3 (a public repository is written and read)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  '        crate::bot::sync::private_check(env.wire, &token, &s.repo)?;' \
  '        let _ = crate::bot::sync::private_check(env.wire, &token, &s.repo);' \
  --expect-fail 'duet_mailbox::tests::a_public_mailbox_is_neither_written_nor_read' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::a_public_mailbox_is_neither_written_nor_read'
# BMX4 (a repository seen private once is never looked at again)
python3 -I scripts/knife.py crates/aibd/src/duet_mailbox.rs \
  'now - *at < PRIVATE_SECS)' \
  'now - *at < PRIVATE_SECS * 1000)' \
  --expect-fail 'duet_mailbox::tests::a_public_mailbox_is_neither_written_nor_read' \
  -- cargo test -p aibd --locked --lib 'duet_mailbox::tests::a_public_mailbox_is_neither_written_nor_read'
# BMX5 (the health check passes a mailbox with no authors)
python3 -I scripts/knife.py crates/aibd/src/bot/health.rs \
  '        Ok(Some(s)) if s.authors.is_empty() => Outcome::Fail(crate::duet_mailbox::NO_AUTHORS),' \
  '        Ok(Some(s)) if s.authors.is_empty() && s.pr == 0 => Outcome::Fail(crate::duet_mailbox::NO_AUTHORS),' \
  --expect-fail 'bot::health::tests::duet_with_no_login_named_stops_at_the_settings' \
  -- cargo test -p aibd --locked --lib 'bot::health::tests::duet_with_no_login_named_stops_at_the_settings'
# BMX6 (an answer that does not say private counts as private: fail open)
python3 -I scripts/knife.py crates/aibd/src/bot/health.rs \
  '        .is_some_and(|v| v["private"].as_bool() == Some(true))' \
  '        .is_some_and(|v| v["private"].as_bool() != Some(false))' \
  --expect-fail 'bot::health::tests::only_a_repository_that_says_private_is_private' \
  -- cargo test -p aibd --locked --lib 'bot::health::tests::only_a_repository_that_says_private_is_private'
# BMX7 (the plugin page lets a mailbox with no authors open the tabs)
python3 -I scripts/knife.py crates/aibd/src/bot/connect.rs \
  '        (Some(_), _) if !gh.authors => item(' \
  '        (Some(_), _) if !gh.authors && gh.unreadable => item(' \
  --expect-fail 'bot::connect::tests::a_mailbox_with_no_login_or_not_private_says_what_is_missing' \
  -- cargo test -p aibd --locked --lib 'bot::connect::tests::a_mailbox_with_no_login_or_not_private_says_what_is_missing'
# BMX0 control: a word after a comment changes nothing; every test above stays green
cargo run -q --locked -p aib-xtask -- knife-control --name BMX0 \
  --mark crates/aibd/src/duet_mailbox.rs "    // Andy 12-22: no login named, no letter and no reply (anyone could answer as the bot)" \
  --named 'duet_mailbox::tests::with_no_login_named_nothing_goes_and_no_reply_counts' \
  --named 'duet_mailbox::tests::a_public_mailbox_is_neither_written_nor_read' \
  --named 'duet_mailbox::tests::the_last_stop_is_kept_for_the_page_and_cleared_when_a_pass_goes_through' \
  --named 'bot::health::tests::duet_with_no_login_named_stops_at_the_settings' \
  --named 'bot::health::tests::only_a_repository_that_says_private_is_private' \
  --named 'bot::connect::tests::a_mailbox_with_no_login_or_not_private_says_what_is_missing' \
  -- cargo test -p aibd --locked --lib -- duet_mailbox:: bot::health:: bot::connect::
