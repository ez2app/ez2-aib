#!/usr/bin/env bash
# aib-knives: os=any
# UL1–UL11 (18992 12-15; DESIGN-usage-limit-relay-18992-1215 §1, 9ad07 from Andy's r40o
# screenshot): a turn that failed on its account's limit comes back in aibd's words (the account's
# own name, when it frees in the page's zone), usage_limit on the post, none of the program's
# English; a 429, a bad key or a failed login keep 「沒做成:<原因>」.
# Not knifed: the seat.turn_failed event's code / usage_limit (the post is; the event is the same
# value); the account's name from a started program (the e2e seat has no account-relay book).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
R=crates/aibd/src/reply_back.rs
A=crates/aibd/src/account_relay.rs
T=crates/aibd/src/threads.rs
# the test names written out: the knife contract reads only $1..$9
e2e() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_turn_at_its_accounts_limit_comes_back_in_aibds_words \
  -- cargo test -p aibd --locked --test turn_usage_limit a_turn_at_its_accounts_limit_comes_back_in_aibds_words; }
words() { python3 -I scripts/knife.py crates/aibd/src/reply_back.rs "$1" "$2" \
  --expect-fail reply_back::tests::an_account_at_its_limit_is_said_in_aibds_words \
  -- cargo test -p aibd --locked --lib reply_back::tests::an_account_at_its_limit_is_said_in_aibds_words; }
told() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_used_up_account_is_told_from_other_failures \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_used_up_account_is_told_from_other_failures; }
# UL1 the program's English still posted (reason: english_posted)
e2e crates/aibd/src/reply_back.rs '        Some(l) => Some(limit_words(l, &crate::display::display_tz())),' '        Some(l) => Some(format!("{}{}", limit_words(l, &crate::display::display_tz()), a.failed.as_deref().unwrap_or_default())),'
# UL2 said as any failure (reason: limit_as_any_failure)
e2e crates/aibd/src/reply_back.rs '        Some(why) if limit.is_some() => (why.clone(), Vec::new()),' '        Some(why) if limit.is_some() => (format!("沒做成:{why}"), Vec::new()),'
# UL3 the page's zone not used (reason: limit_words_wrong)
words '        let at = i64::try_from(at).ok()?.checked_add(off * 3600)?;' '        let at = i64::try_from(at).ok()?.checked_add(off * 0)?;'
# UL4 a time made up when none was said (reason: unknown_made_up)
words '    let when = l.resets_at.and_then(|at| {' '    let when = l.resets_at.or(Some(0)).and_then(|at| {'
# UL11 an account with no name said as 「」 (afb95 §1 N; reason: empty_name_said)
words '        Some("") => who.push_str("「(未命名)」"),' '        Some("") => who.push_str("「」"),'
# UL5 usage_limit not written on the post (reason: usage_limit_not_on_post)
e2e crates/aibd/src/threads.rs '            post_item.insert("usage_limit".into(), l.clone());' '            post_item.insert("usage_limit_x".into(), l.clone());'
# UL6 usage_limit not read back (reason: usage_limit_not_on_post)
e2e crates/aibd/src/threads.rs $'            "not_running",\n            "usage_limit",\n            "mood",' $'            "not_running",\n            "usage_limit_x",\n            "mood",'
# UL7 the post's failed keeps the English (reason: failed_kept_english)
e2e crates/aibd/src/reply_back.rs $'        &o.post_id,\n        failed,' $'        &o.post_id,\n        a.failed.clone().or(failed),'
# UL8 a 429 taken for a used-up account (reason: other_said_limit)
told $'        || low.contains("exceeded your current quota")\n}' $'        || low.contains("exceeded your current quota")\n        || low.contains("429")\n}'
# UL9 claude's weekly words not told (reason: limit_not_told)
told $'    low.contains("hit your weekly limit")\n        || low.contains("hit your usage limit")' $'    low.contains("hit your weekly limit_x")\n        || low.contains("hit your usage limit")'
# UL10 when it frees not read (reason: limit_said_wrong)
told '        resets_at: reset_from_text(why, now),' '        resets_at: reset_from_text(why, now).filter(|_| false),'
echo "knives-usage-limit: 全咬"
