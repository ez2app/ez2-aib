#!/usr/bin/env bash
# aib-knives: os=unix
# GC1–GC12, GO6, HD1–HD6 (6770f; ebab8 11-28 10:23; DECISION-guide-nonblocking-ebab8-1128 §三
# Q4 / Q5, §七 4; 3e53b OPINION-guide L13 / GO6): a fact the guide reads (a seat open's outcome,
# claude's login, claude's signature, the guide's own records) is journalled as guide.changed
# {fact, now} when it changes — never at its first sight, never when it is the same again, and a
# `checking` that ends is a change; "don't remind me again" is a record of its own beside the
# tour's, written over, read only when it is one, and never puts away a security warning. Each,
# broken, turns its own test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
kg() { python3 -I scripts/knife.py crates/aibd/src/guide.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
kgi() { python3 -I scripts/knife.py crates/aibd/src/guide.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test guide "$3"; }
kp() { python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
ks() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
kv() { python3 -I scripts/knife.py crates/aibd/src/server.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
kw() { python3 -I scripts/knife.py crates/aibd/src/workspace.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# GC1 a fact's first sight is a change (a guide.changed at every start)
kg '    seen.insert(fact, now).is_some_and(|was| was != now)' '    seen.insert(fact, now).is_none_or(|was| was != now) // knife' guide::tests::a_fact_is_journalled_when_it_changes_and_a_check_that_ends_is_a_change
# GC2 the same again is a change
kg '    seen.insert(fact, now).is_some_and(|was| was != now)' '    seen.insert(fact, now).is_some() // knife' guide::tests::a_fact_is_journalled_when_it_changes_and_a_check_that_ends_is_a_change
# GC3 a check that ends is not a change (the page shows `checking` until it reads again)
kg '    if seen.get(fact) == Some(&CHECKING) {' '    if seen.get(fact) == Some(&CHECKING) && false { // knife' guide::tests::a_fact_is_journalled_when_it_changes_and_a_check_that_ends_is_a_change
# GC4 a check that ended is taken as ending again
kg '        seen.remove(fact);' '        let _ = &seen; // knife' guide::tests::a_fact_is_journalled_when_it_changes_and_a_check_that_ends_is_a_change
# GC5 the event is not guide.changed
kg '        event_type: CHANGED.into(),' '        event_type: EVENT.into(), // knife' guide::tests::a_fact_is_journalled_when_it_changes_and_a_check_that_ends_is_a_change
# GC6 a refused seat open is taken as opened
ks '    if status.is_success() {' '    if status.is_success() || status.is_client_error() { // knife' guide::tests::a_fact_is_journalled_when_it_changes_and_a_check_that_ends_is_a_change
# GC7 claude's look in the guide is not watched
kg '    noticed("claude", claude);' '    let _ = claude; // knife' guide::tests::each_fact_the_guide_reads_journals_its_change_where_it_is_learned
# GC8 the background signature check that the guide waits on does not say it ended
kp '        crate::guide::checked(name, ended_word(l.kind, look_quick(name, &dirs).is_some()));' '        let _ = (l, ended_word); // knife' guide::tests::each_fact_the_guide_reads_journals_its_change_where_it_is_learned
# GC9 claude's login is not watched
kw '        crate::guide::noticed("login", if yes { "logged_in" } else { "logged_out" });' '        let _ = yes; // knife' guide::tests::each_fact_the_guide_reads_journals_its_change_where_it_is_learned
# GC10 a seat open's outcome is not watched
ks '        let _ = tokio::task::spawn_blocking(move || crate::guide::noticed_in(&store, "seat", now))' '        let _ = now; let _ = tokio::task::spawn_blocking(move || crate::guide::noticed_in(&store, "seat", "open_ok")) // knife' guide::tests::each_fact_the_guide_reads_journals_its_change_where_it_is_learned
# GC11 the tour's record is written and no change is journalled
kg '            changed_in(&store, "record", "done");' '            // knife' guide::tests::each_fact_the_guide_reads_journals_its_change_where_it_is_learned
# GC12 nothing is journalled: the store is never hooked
kv '    crate::guide::install(state.store.clone());' '    let _ = &state; // knife' guide::tests::each_fact_the_guide_reads_journals_its_change_where_it_is_learned
# GO6 "don't remind me again" puts away a security warning
kg '        "alerts": f.alerts,' '        "alerts": (if f.hidden == Some(true) { Vec::new() } else { f.alerts.clone() }), // knife' guide::tests::hiding_the_guide_is_its_own_field_and_never_puts_away_a_warning
# GO6b a claude not signed by its maker carries no warning
kg '        Some(LookKind::Unsigned) => vec!["claude_unsigned"],' '        Some(LookKind::Unsigned) => Vec::new(), // knife' guide::tests::hiding_the_guide_is_its_own_field_and_never_puts_away_a_warning
# HD1 the GET does not say whether the guide is hidden
kg '        "hidden": f.hidden,' '        "hidden": f.hidden.map(|_| false), // knife' guide::tests::hiding_the_guide_is_its_own_field_and_never_puts_away_a_warning
# HD2 a record not of its shape is read as one
kg '    is_time(v.get("at")?.as_str()?).then_some(())?;' '    let _ = is_time(v.get("at")?.as_str()?); // knife' guide::tests::the_hide_record_is_written_over_and_read_only_when_it_is_one
# HD3 hiding writes the tour's record
kg $'    let p = hide_path(data);\n    if let Ok(m)' $'    let p = record_path(data); // knife\n    if let Ok(m)' guide::tests::the_hide_record_is_written_over_and_read_only_when_it_is_one
# HD4 a link at the record is written through
kg '        if !m.is_file() {' '        if !m.is_file() && false { // knife' guide::tests::the_hide_record_is_written_over_and_read_only_when_it_is_one
# HD5 the record is written in place of a temporary one moved over it (a half-written record)
kg '        .and_then(|()| std::fs::rename(&tmp, &p))' '        .and_then(|()| std::fs::copy(&tmp, &p).map(|_| ())) // knife' guide::tests::the_hide_record_is_written_over_and_read_only_when_it_is_one
# HD6 (through a real aibd) the act takes more than `hide`
kgi '        Some(o) if o.keys().all(|k| k == "type" || k == "hide") => {' '        Some(o) => { // knife' hiding_the_guide_is_its_own_record_and_each_write_is_journalled
# N4 (f163c REVIEW-chain 1b78) the background check starts before `checking` is noted
kp '    crate::guide::noticed(name, "checking");' '    let _ = name; // knife' guide::tests::checking_is_noted_before_the_check_starts
# N6 (f163c REVIEW-chain 1b78) a check out of time ends as unsigned
kp '    if kept {' '    if kept || matches!(kind, LookKind::Unsigned) { // knife' session_policy_setup::tests::a_check_out_of_time_ends_unknown_not_unsigned
echo "guide-changed knives: 22/22 bite"
