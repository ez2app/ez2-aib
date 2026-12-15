#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# CE (001c4 12-10, IFACE-host-site-ai r1 a): a site is the table's code of 8; a log says first what
# became of it, never takes another's time for a push's, never sends half a line, a visitor or an old
# error as a new one; a clear too soon says how long. Each knife must turn its own test red. Run from
# the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# CE1 a word given twice is the last one's
k cardentry.rs '        if twice {' '        if twice && false { // knife' cardentry::tests::the_words_and_nothing_else
# CE2 more lines than the limit
k cardentry.rs '            ((1..=max).contains(&n) && n.to_string() == *value).then_some(n)' \
  '            ((1..=max + 1).contains(&n) && n.to_string() == *value).then_some(n) // knife' cardentry::tests::the_words_and_nothing_else
# CE3 a push nobody made is the first one
k cardentry.rs '        .find(|r| r.push_id == id)' '        .find(|r| r.push_id == id || !id.is_empty()) // knife' cardentry::tests::a_pushs_time_is_the_ledgers
# CE4 a ledger that cannot be read is one without the push
k cardentry.rs '    let rows = plan::ledger_rows(&text).ok_or(No::Unread)?;' \
  '    let rows = plan::ledger_rows(&text).ok_or(No::PushUnknown)?; // knife' cardentry::tests::a_pushs_time_is_the_ledgers
# CE5 WordPress's file is read as the container's root
k cardentry.rs '            a.extend(["sudo", "-u", &spec.code, "--"].map(str::to_owned));' \
  '            a.extend(["sudo", "-u", "root", "--"].map(str::to_owned)); // knife' cardentry::tests::each_source_is_read_where_it_is_and_as_whom
# CE6 a link is followed
k cardentry.rs '[ -f \"$f\" ] && [ ! -L \"$f\" ] && [ -r \"$f\" ] || { echo unread; exit 0; }; \' \
  '[ -f \"$f\" ] && [ -r \"$f\" ] || { echo unread; exit 0; }; \' cardentry::tests::a_file_that_is_not_there_is_not_one_that_cannot_be_read
# CE7 the second right at the push is old
k cardentry.rs '            let is_old = |t: &Option<When>| matches!(t, Some(When::At(t)) if *t < since);' \
  '            let is_old = |t: &Option<When>| matches!(t, Some(When::At(t)) if *t <= since); // knife' cardentry::tests::only_what_came_after_with_its_further_lines
# CE8 an old error's further lines are new ones
k cardentry.rs '                next.map_or(all.len(), |n| i + 1 + n)' '                next.map_or(all.len(), |n| i + 1 + n * 0) // knife' \
  cardentry::tests::only_what_came_after_with_its_further_lines
# CE9 the web server's local time is taken for UTC
k cardentry.rs '        (line_time(line).filter(|_| own)?, Some(off))' \
  '        (line_time(line).filter(|_| own)?, Some(off * 0)) // knife' cardentry::tests::the_web_servers_times_are_local
# CE10 WordPress's UTC is taken for local time
k cardentry.rs '        (line_time(&format!("[{clock} UTC]"))?, zone_offset(zone))' \
  '        (line_time(&format!("[{clock} UTC]"))?, zone_offset(zone).map(|_| off)) // knife' cardentry::tests::only_what_came_after_with_its_further_lines
# CE11 half a line is sent
k cardentry.rs '    let body = if full {' '    let body = if full && false { // knife' cardentry::tests::the_newest_are_kept_and_a_cut_is_said
# CE12 the oldest are kept
k cardentry.rs '        lines: new[skip..].to_vec(),' '        lines: new[..new.len() - skip].to_vec(), // knife' cardentry::tests::the_newest_are_kept_and_a_cut_is_said
# CE13 what could not be read is a file that is not there
k cardentry.rs "        None if head == \"absent\" => return Err(No::Absent)," \
  "        None if head == \"absent\" || head == \"unread\" => return Err(No::Absent), // knife" cardentry::tests::what_is_not_a_log_is_never_an_empty_one
# CE14 the visitor's address is sent
k cardentry.rs "        rest = &after[after.find([',', ' ']).unwrap_or(after.len())..];" \
  "        rest = &after[after.find([',', ' ']).unwrap_or(after.len()) * 0..]; // knife" cardentry::tests::a_visitor_is_not_in_the_web_servers_lines
# CE15 what they asked for is sent
k cardentry.rs '        rest = &after[end..];' '        rest = &after[end * 0..]; // knife' cardentry::tests::a_visitor_is_not_in_the_web_servers_lines
# CE16 an address in the message is sent
k cardentry.rs '        if word.parse::<std::net::Ipv4Addr>().is_ok() {' \
  '        if word.parse::<std::net::Ipv4Addr>().is_ok() && false { // knife' cardentry::tests::a_visitor_is_not_in_the_web_servers_lines
# CE17 the web server's lines go out as any other
k cardentry.rs '        let sent = if source == Source::Web {' '        let sent = if source == Source::Web && false { // knife' \
  cardentry::tests::a_visitor_is_not_in_the_web_servers_lines
# CE18 how long to wait is not said
k cachecmd.rs '    rest.rsplit_once(" again in ")?.1.parse().ok()' '    rest.rsplit_once(" again in ")?.1.parse().ok().filter(|n: &u64| *n == 0) // knife' \
  cardentry::tests::a_clear_too_soon_says_how_long
# CE19 a site another customer's record names is on the list
k cardcall.rs '            Err("record_of_another") => {}' \
  '            Err("record_of_another") => list.push(serde_json::json!({ "code": row.code, "domain": row.domain })), // knife' \
  cardcall::tests::the_list_of_sites_names_the_tables_codes
# CE20 a site the member does not reach is on the list
k cardcall.rs '    for row in mine.iter().filter(|r| who.reaches(&r.site)) {' \
  '    for row in mine.iter().filter(|r| who.reaches(&r.site) || true) { // knife' cardcall::tests::the_list_of_sites_names_the_tables_codes
# CE21 the host's own code of a site is taken too
k cardcall.rs '            Of::Code(x) => c.code == x,' '            Of::Code(x) => c.code == x || c.site == x, // knife' cardcall::tests::only_the_customers_own_sites
# CE22 a file just rotated is an empty log
k cardentry.rs '{ [ -z \"$p\" ] || tail -n \"$n\" -- \"$p\"; tail -n \"$n\" -- \"$f\"; } \' \
  '{ tail -n \"$n\" -- \"$f\"; } \' cardentry::tests::a_file_just_rotated_is_read_with_the_one_before
# CE23 a link in the place of the one before is followed
k cardentry.rs '[ -z \"$p\" ] || { [ -f \"$p\" ] && [ ! -L \"$p\" ] && [ -r \"$p\" ]; } || { echo unread; exit 0; }; \' \
  '[ -z \"$p\" ] || { [ -f \"$p\" ] && [ -r \"$p\" ]; } || { echo unread; exit 0; }; \' cardentry::tests::a_file_just_rotated_is_read_with_the_one_before
# CE24 packed files that were not read are no cut
k cardentry.rs '        cut: more || skip > 0 || (from == 0 && (full || older)),' \
  '        cut: more || skip > 0 || (from == 0 && (full || older && false)), // knife' cardentry::tests::older_files_are_a_cut_when_they_could_matter
# CE25 an error in a zone not known here belongs to the old one before it
k cardentry.rs '    Some(at.map_or(When::Unknown, When::At))' \
  '    Some(at.map_or(When::Unknown, When::At)).filter(|w| *w != When::Unknown) // knife' cardentry::tests::an_error_in_another_zone_is_a_line_of_its_own
# CE26 and its time is said to be known
k cardentry.rs '            (from, all.is_empty() || (known && !unsure))' \
  '            (from, all.is_empty() || (known && (!unsure || true))) // knife' cardentry::tests::an_error_in_another_zone_is_a_line_of_its_own
# CE27 another zone is taken for UTC
k cardentry.rs '        "Asia/Taipei" => Some(8 * 3600),' '        "Asia/Taipei" => Some(0), // knife' cardentry::tests::an_error_in_another_zone_is_a_line_of_its_own
# CE28 a date printed by a message is the line's own time
k cardentry.rs '        (line_time(line).filter(|_| own)?, Some(off))' \
  '        (line_time(line).filter(|_| own || true)?, Some(off)) // knife' cardentry::tests::a_further_line_that_starts_with_a_date_is_not_a_line_of_its_own
# CE29 what they asked for is sent from its first comma on
k cardentry.rs "        let end = after.find([' ', '\"']).unwrap_or(after.len());" \
  "        let end = after.find([' ', '\"', ',']).unwrap_or(after.len()); // knife" cardentry::tests::a_visitor_is_not_in_the_web_servers_lines
# CE30 an IPv6 address in the message is sent
k cardentry.rs '        out.push_str(if found.is_some() { HIDDEN } else { run });' \
  '        out.push_str(if found.is_some() && false { HIDDEN } else { run }); // knife' cardentry::tests::an_ipv6_address_is_hidden_and_code_is_not
# CE31 code is hidden as an address
k cardentry.rs '        .find(|w| address(w) && !rest[w.len()..].starts_with(word));' \
  '        .find(|w| address(w) && (!rest[w.len()..].starts_with(word) || true)); // knife' cardentry::tests::an_ipv6_address_is_hidden_and_code_is_not
