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
  '    let kept = swap(st, seat_id, was.resume_id.clone(), conv).await;' \
  '    let kept = swap(st, seat_id, Some(conv.clone()), conv).await;' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-gone (a conversation that is gone is gone back to)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '        .find(|c| files.last_written(c).is_some())' \
  '        .find(|c| files.last_written(c).is_some() || !c.is_empty())' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-brand (a brand that cannot go back is not refused as such)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '        return Err(refused("brand_begins_anew"));' \
  '        return Err(refused("conversation_gone"));' \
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
  '        Talk::Back => crate::seat_talk::anew(&st, seat_id, by).await.map(|x| x.0),' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-older (what a seat from before left is forgotten)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '    remember(st, &was).await;' \
  '    remember(st, &aib_store::SeatMeta { resume_id: None, ..was }).await;' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-quiet-one (a conversation nothing was said in hides the one before it)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '        .find(|c| files.last_written(c).is_some())' \
  '        .take(1).find(|c| files.last_written(c).is_some())' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-failed (a start that failed leaves the seat on the other conversation)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '                swap(st, seat_id, Some(conv), was).await;' \
  '                swap(st, seat_id, Some(was), conv).await;' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# sta-journal (the journal does not say it was a restart)
python3 -I scripts/knife.py crates/aibd/src/seat_talk.rs \
  '        "seat.restarted",' \
  '        "seat.talk",' \
  --expect-fail 'every_brand_begins_anew_and_goes_back_or_says_why_not' \
  -- cargo test -p aibd --locked --test seat_talk 'every_brand_begins_anew_and_goes_back_or_says_why_not'
# STA0 control: a word after a comment changes nothing
cargo run -q --locked -p aib-xtask -- knife-control --name STA0 \
  --mark crates/aibd/src/seat_talk.rs "/// The conversation left last that claude still has, in any folder a seat may use." \
  --named 'seat_talk::tests::a_word_aibd_does_not_know_is_not_another' \
  -- cargo test -p aibd --locked --lib -- seat_talk::
