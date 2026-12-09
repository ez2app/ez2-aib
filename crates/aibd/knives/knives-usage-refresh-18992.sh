#!/usr/bin/env bash
# aib-knives: os=unix
# UR1–UR28 (18992 12-09; 5b560 丙 + account_usage_refresh, contract with aeb5c / 9ad07 REVIEW-pr981): the
# stream's limits kept in aibd's own store, merged with the probe files, and a once-a-minute refresh that
# reads a running seat's newest line again (no CLI). Each, broken, turns its test red. os=unix: UR10 is a
# symlink (the Windows run of the rest is not_yet_windows_verified).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
au() { python3 -I scripts/knife.py crates/aibd/src/account_usage.rs "$2" "$3" \
  --expect-fail "account_usage::tests::$1" \
  -- cargo test -p aibd --locked --lib "account_usage::tests::$1"; }
# UR1 claude's five_hour is no window (reason: stream_rows)
au a_stream_line_becomes_checked_rows '        "five_hour" => Some("5h"),' '        "five_hour" => None,'
# UR2 codex's 5-hour window by another length (reason: codex_by_length)
au a_stream_line_becomes_checked_rows '            300 => Some("5h"),' '            301 => Some("5h"),'
# UR3 a stream row not checked as a probe's (reason: stream_rows)
au a_stream_line_becomes_checked_rows '        let Some(mut r) = record(&v) else {' '        let Some(mut r) = record(&v).or(Some(v.clone())) else {'
# UR4 observed_at not from the line's seen_at (reason: observed_is_seen)
au a_stream_line_becomes_checked_rows '    let observed_at = q["seen_at"].as_u64().map(crate::install::rfc3339);' '    let observed_at = q["seen_at"].as_u64().map(crate::install::rfc3339).and(None::<String>);'
# UR5 fetched_at not the time given (reason: fetched_given)
au a_stream_line_becomes_checked_rows '        r["fetched_at"] = json!(fetched_at);' '        r["fetched_at"] = json!(fetched_at.len());'
# UR6 a tie shows the store's, not the probe's (reason: newer_per_window)
au the_newer_of_probe_and_stream_is_shown '            .any(|f| same_key(f, &s) && observed(f) >= observed(&s));' '            .any(|f| same_key(f, &s) && observed(f) > observed(&s));'
# UR7 an older probe row of another tier stays beside the newer stream row (reason: newer_per_window)
au the_newer_of_probe_and_stream_is_shown '        rows.retain(|f| !same_key(f, &s));' '        rows.retain(|f| !same_key(f, &s) || f["tier"] != s["tier"]);'
# UR8 a tie in the store keeps the old row (reason: tie_not_taken)
au the_store_keeps_the_newer_row '            Some(i) if observed(&n) >= observed(&old[i]) => old[i] = n,' '            Some(i) if observed(&n) > observed(&old[i]) => old[i] = n,'
# UR9 the store grows past MAX_FILES (reason: store_unbounded)
au the_store_keeps_the_newer_row '            None if old.len() < MAX_FILES => old.push(n),' '            None if old.len() <= MAX_FILES => old.push(n),'
# UR10 the store read through a link (reason: link_read)
au the_store_reads_back_checked_rows '    let plain = std::fs::symlink_metadata(p)' '    let plain = std::fs::metadata(p)'
# UR11 another format read as the store (reason: other_format_read)
au the_store_reads_back_checked_rows '        .filter(|v| v["schema"] == STORE_FORMAT)' '        .filter(|v| v["schema"] == STORE_FORMAT || v["rows"].is_array())'
# UR12 a stored row not checked again (reason: bad_row_read / unchecked_field_read)
au the_store_reads_back_checked_rows '            let mut r = record(&x)?;' '            let mut r = record(&x).or(Some(row.clone()))?;'
# UR13 a refresh inside the minute runs (reason: wait_rounded_down)
au a_provider_is_refreshed_once_a_minute '            if !wait.is_zero() {' '            if !wait.is_zero() && gone.is_zero() {'
# UR14 the wait rounded down to 0 (reason: wait_rounded_down)
au a_provider_is_refreshed_once_a_minute '                return Err(ms.div_ceil(1000).max(1));' '                return Err(ms / 1000);'
# UR15 one minute for every provider (reason: one_pace_for_all)
au a_provider_is_refreshed_once_a_minute '        if let Some(at) = g.get(engine) {' '        if let Some(at) = g.values().max() {'
# UR16 a gone seat's line read again (reason: gone_seat_read)
au a_refresh_reads_only_a_running_seats_line '    if !live.contains(&seat) {' '    if !live.contains(&seat) && seat.is_empty() {'
# UR17 nothing read is ok (reason: no_seat_state)
au a_refresh_answer_says_where_its_numbers_came_from '        a["state"] = json!("no_open_seat");' '        a["state"] = json!("ok");'
# UR18 nothing read still says a time (reason: no_seat_time)
au a_refresh_answer_says_where_its_numbers_came_from '        a["fetched_at"] = Value::Null;' '        a["fetched_at"] = json!(now);'
# UR19 with no probe folder the store's rows are not shown (reason: old_rows_dropped)
au a_refresh_answer_says_where_its_numbers_came_from '        None if !store.is_empty() => json!({ "state": "ok", "rows": merged(vec![], store) }),' '        None if !store.is_empty() => json!({ "state": "ok", "rows": merged(vec![], store).into_iter().take(0).collect::<Vec<_>>() }),'
# UR20 gemini kept under its own name, not agy's
au only_the_page_keys_are_providers '    ("gemini", "agy"),' '    ("gemini", "gemini"),'
# UR21 a line with no seat keeps the old seat (reason: old_seat_kept)
python3 -I scripts/knife.py crates/aibd/src/usage.rs '            None => said.remove(brand),' '            None => said.get(brand).cloned(),' \
  --expect-fail usage::tests::a_brands_line_keeps_the_seat_that_said_it \
  -- cargo test -p aibd --locked --lib usage::tests::a_brands_line_keeps_the_seat_that_said_it
# UR22 the refresh is no listed page act (the version list; every_page_act_arm_is_listed)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs '    crate::account_usage::REFRESH,' '    // crate::account_usage::REFRESH,' \
  --expect-fail seat_input::tests::every_page_act_arm_is_listed \
  -- cargo test -p aibd --locked --lib seat_input::tests::every_page_act_arm_is_listed
# UR23 the refresh runs while dry (it writes the store; reason: write_runs_dry)
python3 -I scripts/knife.py crates/aibd/src/dryrun.rs '    crate::account_usage::KIND,' '    crate::account_usage::KIND, crate::account_usage::REFRESH,' \
  --expect-fail dryrun::tests::while_dry_only_the_listed_acts_run \
  -- cargo test -p aibd --locked --lib dryrun::tests::while_dry_only_the_listed_acts_run
# UR24–UR28 (afb95 REVIEW-usage-refresh N1, 5b560 12-09 r9): the same numbers are not written again
# within a minute
# UR24 a newer observed_at alone counts as new numbers (reason: times_told_apart)
au the_same_numbers_are_not_written_again_within_a_minute '                o.remove("observed_at");' '                let _ = o.get("observed_at");'
# UR25 new numbers are not written (reason: new_numbers_not_written)
au the_same_numbers_are_not_written_again_within_a_minute '    let same = was == numbers;' '    let same = was == numbers || !numbers.is_empty();'
# UR26 a refresh does not write (reason: refresh_not_written)
au the_same_numbers_are_not_written_again_within_a_minute '    refresh || !same || !recent' '    (refresh && was.is_empty()) || !same || !recent'
# UR27 a minute on is still too soon (reason: minute_not_written)
au the_same_numbers_are_not_written_again_within_a_minute '    let recent = now.saturating_duration_since(*at) < Duration::from_secs(SAME_WRITE_SECS);' '    let recent = now.saturating_duration_since(*at) <= Duration::from_secs(SAME_WRITE_SECS);'
# UR28 the first line is not written (reason: first_not_written)
au the_same_numbers_are_not_written_again_within_a_minute '        return true;' '        return refresh;'
echo "knives-usage-refresh: 全咬"
