#!/usr/bin/env bash
# aib-knives: os=unix
# B1–B17 (c2f0b 11-30 / 12-01; B11–B16 site <domain> and the web look, fc7f9 23:30; DECISION-council-ez2scope-ebab8-1130 r1 §3 F2 / F3 / F6a, §10;
# DESIGN-ez2host-batch1-shapes-6770f-1130 §2): the Ez2 host card shapes the gate's batch-1 lines
# (sites / usage / backup / plan) into its fields; not read is null, not named is "none", never 0
# or a guess. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
eb() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "ez2_host::tests::$3"; }
# B1 (F2) a state word not running / stopped reaches the card
eb '                let st = if matches!(st, "running" | "stopped" | "waiting_dns") {' \
   '                let st = if !st.is_empty() { // knife' \
   the_sites_lines_become_domain_and_state_rows
# B2 (gate DOMAIN_MAX) a domain longer than 47 is taken
eb '    s.len() <= 47' \
   '    s.len() <= 253 // knife' \
   the_sites_lines_become_domain_and_state_rows
# B3 (f163c: 讀不到 / 未載明 分開) none is taken where it means nothing
eb '        ("none", _) if none_ok => json!("none"),' \
   '        ("none", _) if none_ok || !none_ok => json!("none"), // knife' \
   the_usage_lines_become_one_row_a_site_with_null_for_unread
# B4 (F3) a disk size of none reads as no limit
eb '            "disk" => ("disk_used", "disk_size", false),' \
   '            "disk" => ("disk_used", "disk_size", true), // knife' \
   the_usage_lines_become_one_row_a_site_with_null_for_unread
# B5 (F6a) a backup day not of the day shape reaches the card
eb '                    w if day_ok(w) => json!(w),' \
   '                    w if !w.is_empty() => json!(w), // knife' \
   the_backup_lines_become_a_day_none_or_null
# B6 (F6a) month 13 is a day
eb '            _ => 0,' \
   '            _ => 31, // knife' \
   the_backup_lines_become_a_day_none_or_null
# B7 (plan tab) a term the table does not name reads as not read
eb '            ["term", "none"] => p["term"] = json!("none"),' \
   '            ["term", "none"] => p["term"] = Value::Null, // knife' \
   the_plan_lines_say_named_not_named_or_not_read
# B8 (plan tab) a cap the table does not name reads as not read
eb '            ["plan", w] => p["disk_cap"] = value_of(w, true),' \
   '            ["plan", w] => p["disk_cap"] = value_of(w, false), // knife' \
   the_plan_lines_say_named_not_named_or_not_read
# B9 (plan tab) the plan answer is not shaped for the card
eb '        Out::Plan => Some(("plan", plan_of(lines))),' \
   '        Out::Plan => { let _ = plan_of(lines); None } // knife' \
   each_row_names_the_field_its_answer_is_shaped_into
# B10 (F3) the usage answer is shaped as sites
eb '        Out::Usage => Some(("usage", usage_of(lines))),' \
   '        Out::Usage => Some(("usage", sites_of(lines))), // knife' \
   each_row_names_the_field_its_answer_is_shaped_into
# B11 (3e53b / ebab8 23:27:55) the look goes to a domain the gate did not answer for
eb '    asked.filter(|d| site_of(lines)["domain"].as_str() == Some(d.as_str()))' \
   '    asked.filter(|d| !d.is_empty() || site_of(lines)["domain"].as_str() == Some(d.as_str())) // knife' \
   the_site_lines_become_one_row
# B12 (F25 ssl_until) a non-leap year's Feb 29 is taken as a day
eb '        let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));' \
   '        let leap = y.is_multiple_of(4) || (!y.is_multiple_of(100) || y.is_multiple_of(400)); // knife' \
   the_web_look_reads_status_times_and_the_sites_certificate
# B13 (F25) a day past its month's end (11-31) is taken
eb '        (1..=last).contains(&d)' \
   '        (1..=31).contains(&d) || last == 0 // knife' \
   the_web_look_reads_status_times_and_the_sites_certificate
# B14 (fc7f9 23:30: web.code is 'timeout') curl's own time-out is written as nothing came back
eb '            v["code"] = json!("timeout");' \
   '            v["code"] = Value::Null; // knife' \
   the_web_look_reads_status_times_and_the_sites_certificate
# B15 (3e53b L1) an all-digit last label (an address's shape) is a site row
eb '            .is_some_and(|t| t.bytes().any(|b| b.is_ascii_lowercase()))' \
   '            .is_some_and(|t| t.bytes().any(|b| b.is_ascii_lowercase() || b.is_ascii_digit())) // knife' \
   the_site_lines_become_one_row
# B16 (fc7f9 23:30) the site row has no web / ssl_until fields to fill
eb '        "backup": null, "web": null, "ssl_until": null,' \
   '        "backup": null, // knife' \
   the_site_lines_become_one_row
# B17 (fc7f9 04:24) the page is told the site row takes a container code
eb '"arg": match a.arg { Arg::None => "none", Arg::Ct => "ct", Arg::Domain | Arg::AnyDomain => "site" },' \
   '"arg": match a.arg { Arg::None => "none", Arg::Ct => "ct", Arg::Domain => "ct", Arg::AnyDomain => "site" }, // knife' \
   the_card_actions_are_one_table_the_page_reads
echo "KNIVES-OK ez2-batch1 17"
