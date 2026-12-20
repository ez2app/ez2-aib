#!/usr/bin/env bash
# aib-knives: os=any
# TU1–TU21 (18992 12-15; TU20–TU21 afb95 12-16 the built-in page only; TU10–TU12 b58db 12-15 via 9ad07: the turn is written before its line; TU13–TU19 codex, FACTS-codex-turn-usage-18992-1215; Andy 18:1x via 9ad07, DESIGN-turn-usage-18992-1215): each turn's own use
# (every model of it; an older claude's usage line), the account it ran on as it was, a cost
# for a key account only; kept owner-only beside the segments; the page is given it, a seat's
# token never, and the account's id never.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
T=crates/aibd/src/turn_usage.rs
S=crates/aibd/src/sessions.rs
O=crates/aibd/src/session_output.rs
G=crates/aibd/src/output_seg.rs
# the test names written out: the knife contract reads only $1..$9
use_() { python3 -I scripts/knife.py crates/aibd/src/turn_usage.rs "$1" "$2" \
  --expect-fail turn_usage::tests::a_turns_usage_is_its_own_not_the_conversations \
  -- cargo test -p aibd --locked --lib turn_usage::tests::a_turns_usage_is_its_own_not_the_conversations; }
acct() { python3 -I scripts/knife.py crates/aibd/src/turn_usage.rs "$1" "$2" \
  --expect-fail turn_usage::tests::a_turn_says_its_account_and_a_keys_cost_only \
  -- cargo test -p aibd --locked --lib turn_usage::tests::a_turn_says_its_account_and_a_keys_cost_only; }
gate() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail turn_usage::tests::the_turn_usage_is_not_given_to_a_seat_token \
  -- cargo test -p aibd --locked --lib turn_usage::tests::the_turn_usage_is_not_given_to_a_seat_token; }
codex_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail turn_usage::tests::a_codex_turn_is_its_last_total_less_the_one_before_it \
  -- cargo test -p aibd --locked --lib turn_usage::tests::a_codex_turn_is_its_last_total_less_the_one_before_it; }
first() { python3 -I scripts/knife.py crates/aibd/src/output_seg.rs "$1" "$2" \
  --expect-fail output_seg::tests::what_goes_beside_a_record_is_there_before_the_record \
  -- cargo test -p aibd --locked --lib output_seg::tests::what_goes_beside_a_record_is_there_before_the_record; }
# TU1 a turn that used nothing kept (reason: empty_turn_kept)
use_ $'    if total == [0; 4] {\n        return None;' $'    if total == [0; 4] && false {\n        return None;'
# TU2 one model's use only (a subagent's left out; reason: a_models_use_left_out)
use_ '            for (name, m) in per {' '            for (name, m) in per.iter().take(1) {'
# TU3 the cache written left out (reason: cache_write_left_out)
use_ '"cache_write": c[3]' '"cache_write": c[3] * 0'
# TU4 an older claude's usage not read (reason: older_usage_not_read)
use_ '        None => total = counts(v.get("usage")?, USAGE_KEYS),' '        None => total = counts(v.get("usage")?, if USAGE_KEYS[0].is_empty() { USAGE_KEYS } else { SINCE_KEYS }),'
# TU5 an OAuth turn given a cost (reason: oauth_cost_given)
acct $'    if key {\n        if let Some(c)' $'    if key || !key {\n        if let Some(c)'
# TU6 the account's id given to the page (reason: account_id_given)
acct '            a.remove("id");' '            a.remove("id-x");'
# TU7 the file others may read (reason: others_may_read)
acct '        o.mode(0o600);' '        o.mode(0o644);'
# TU8 a seat's token given a turn's use (reason: seat_token_gets_turn_usage)
gate crates/aibd/src/sessions.rs '            crate::seat_input::page_reads_accounts(&p).await' '            crate::seat_input::page_reads_accounts(&p).await || true'
# TU9 the result line not heard (reason: turn_not_heard)
gate crates/aibd/src/session_output.rs '                crate::turn_usage::pending(&dir, &self.session, without_eol(raw))' '                crate::turn_usage::pending(&dir, &self.session, without_eol(&raw[..0]))'
# TU10 the turn written after its line is out (a page reading on never sees it; reason: told_after_the_record)
first $'        before(n);\n        match o.file.write_all(rec.as_bytes()) {\n            Ok(()) => {' $'        match o.file.write_all(rec.as_bytes()) {\n            Ok(()) => {\n                before(n);'
# TU11 the turn told another record's n (reason: told_another_n)
first '        before(n);' '        before(n + 1);'
# TU12 a turn given on a line that is not a result (reason: turn_on_another_line)
acct '        if !result {' '        if !result && false {'
# TU13 a codex turn read from its last request only (a tool turn cut short; reason: tool_turn_undercounted)
codex_ crates/aibd/src/turn_usage.rs '            let total = codex_counts(v.pointer("/params/tokenUsage/total")?);' '            let total = codex_counts(v.pointer("/params/tokenUsage/last")?);'
# TU14 a resume's first notice counted into the next turn (reason: resume_replay_counted)
codex_ crates/aibd/src/turn_usage.rs '                (None, _) => run.base = total,' '                (None, _) => run.base = less(total, total),'
# TU15 another turn's notice counted (reason: other_turn_counted)
codex_ crates/aibd/src/turn_usage.rs '                (Some(t), Some(i)) if t == i => run.end = Some(total),' '                (Some(t), Some(i)) if t == i || !i.is_empty() => run.end = Some(total),'
# TU16 cached input added to input (reason: cached_added)
codex_ crates/aibd/src/turn_usage.rs '            Some(json!({"input": d[1], "output": d[2], "total": d[0],' '            Some(json!({"input": d[1] + d[3], "output": d[2], "total": d[0],'
# TU17 the thread's total given as the turn's (reason: total_used_as_turn)
codex_ crates/aibd/src/turn_usage.rs '            run.base = end;' '            run.base = less(end, end);'
# TU18 a codex turn not under aibd's result line for it (reason: codex_turn_not_under_its_result)
codex_ crates/aibd/src/session_output.rs '            let t = shown_turn.as_ref().filter(|_| result);' '            let t = shown_turn.as_ref().filter(|_| result && false);'
# TU19 a codex line not heard for its turn (reason: codex_turn_not_heard)
codex_ crates/aibd/src/session_output.rs '                    crate::turn_usage::pending_codex(&dir, &self.session, without_eol(raw))' '                    crate::turn_usage::pending_codex(&dir, &self.session, without_eol(&raw[..0]))'
# TU20 (afb95 REVIEW-turnusage-18e5cac309 M1) a carried pairing or a user folder page given a turn's account and cost (reason: other_page_gets_turn_usage)
gate crates/aibd/src/seat_input.rs '    !page.preview && !page.carried && !held_as_user_page(page).await' '    !page.preview && (!page.carried || true) && !held_as_user_page(page).await'
# TU21 a preview given them (reason: other_page_gets_turn_usage)
gate crates/aibd/src/seat_input.rs '    !page.preview && !page.carried && !held_as_user_page(page).await' '    (!page.preview || true) && !page.carried && !held_as_user_page(page).await'
