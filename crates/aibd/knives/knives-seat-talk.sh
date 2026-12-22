#!/usr/bin/env bash
# aib-knives: os=unix
# crate::seat_talk: 重開 on a new conversation, or on the one left last (security review pending)
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# sta-word (a word aibd does not know is read as a plain restart)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '        Some(_) => None,' \
  '        Some(_) => Some(Talk::AsItWas),' \
  --expect-fail 'seat_talk::tests::a_word_aibd_does_not_know_is_not_another' \
  -- cargo test -p aibd --locked --lib 'seat_talk::tests::a_word_aibd_does_not_know_is_not_another'
# sta-new (the seat does not keep its new conversation)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '    let kept = swap(st, seat_id, old.clone(), conv).await;' \
  '    let kept = swap(st, seat_id, Some(conv.clone()), conv).await;' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-gone (a conversation that is gone is gone back to)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '        .any(|c| crate::revive::claude_dir_for(c, cwd).join(&name).is_file())' \
  '        .any(|c| !crate::revive::claude_dir_for(c, cwd).join(&name).is_dir())' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-brand (a brand that cannot go back is not refused as such)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '    if meta.provider != "claude" {' \
  '    if meta.provider.is_empty() {' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-unread (a record that cannot be read is told as none)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '        .map_err(|_| "conversations_unreadable")?' \
  '        .unwrap_or_default()' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-quiet (going back begins another conversation unsaid)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '        Talk::Back => crate::seat_talk::back(&st, seat_id, by).await,' \
  '        Talk::Back => crate::seat_talk::anew(&st, seat_id).await,' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-older (what a seat from before left is forgotten)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '    remember(st, seat_id, old).await;' \
  '    remember(st, seat_id, old.and(None)).await;' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# STA0 control: a word after a comment changes nothing
cargo run -q --locked -p aib-xtask -- knife-control --name STA0 \
  --mark crates/aibd/src/seat_talk.rs "/// The conversation left last that claude still has, in any folder a seat may use." \
  --named 'seat_talk::tests::a_word_aibd_does_not_know_is_not_another' \
  -- cargo test -p aibd --locked --lib -- seat_talk::
