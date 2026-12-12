#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# RC (18992 12-11, DESIGN-site-seat-read-by-card r2 §8, r3 §10.1, r5 §12): one record that does not read is
# counted, not in every customer's way; a card's status reads its own site's record only; the line aibd writes
# (aib_cloud::entryline) is the host's grammar word for word. Each knife, put in, must turn its test red. Run from
# the repo root.
set -eo pipefail
set -eu
cu() { python3 -I scripts/knife.py crates/aib-cloud-host/src/customercmd.rs "$1" "$2" --expect-fail "customercmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "customercmd::tests::$3"; }
el() { python3 -I scripts/knife.py crates/aib-cloud/src/entryline.rs "$1" "$2" --expect-fail "cardcall::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "cardcall::tests::$3"; }
cc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/cardcall.rs "$1" "$2" --expect-fail "cardcall::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "cardcall::tests::$3"; }
eu() { python3 -I scripts/knife.py crates/aib-cloud/src/entryline.rs "$1" "$2" --expect-fail "entryline::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "entryline::tests::$3"; }
# RC1 a record that does not read stops every customer again (the folder read whole; red on unread_stops_everyone)
cu '            out.unread.push(name.unwrap_or_default());' \
   '            Err::<(), String>(name.unwrap_or_default())?; // knife' \
   a_record_that_does_not_read_is_counted_not_in_everyones_way
# RC2 a record that does not read passed over without being counted (red on unread_not_counted)
cu '        let Some(rec) = rec else {' \
   '        let Some(rec) = rec.or(Some(Value::Null)) else { // knife' \
   a_record_that_does_not_read_is_counted_not_in_everyones_way
# RC3 the answer to sites does not say how many did not read (red on unread_not_told)
cu '    json!({ "tenant_id": tenant, "sites": list, "unread": unread })' \
   '    json!({ "tenant_id": tenant, "sites": list, "unread": unread * 0 }) // knife' \
   a_record_that_does_not_read_is_counted_not_in_everyones_way
# RC4 a card's status reads the whole folder again (red on status_reads_whole_folder)
cu '    if !permitted(roles, Request::Status) {' \
   '    if !permitted(roles, Request::Status) || tenant_sites(tenant, None, records).is_err() { // knife' \
   a_cards_status_reads_its_own_sites_record_only
# RC5 the record not asked whose it is (red on status_of_someone_elses)
cu '    if aib_cloud::site::record_tenant(&rec) != Some(tenant) {' \
   '    if aib_cloud::site::record_tenant(&rec) != Some(tenant) && false { // knife' \
   a_cards_status_reads_its_own_sites_record_only
# RC6 (aeb5c r4 M5) the cache's word as OFFERS names it, not as parse reads it (red on cache_line_not_read)
el '        EntryAsk::CacheFlush => format!("entry site {c} cache flush"),' \
   '        EntryAsk::CacheFlush => format!("entry site {c} cache-flush"), // knife' \
   every_line_aibd_writes_reads_as_what_it_asks
# RC7 (aeb5c r4 M5) the number of lines without its key (red on logs_line_not_read)
el '            format!("entry site {c} logs {} lines {lines} {span}", source.word())' \
   '            format!("entry site {c} logs {} {lines} {span}", source.word()) // knife' \
   every_line_aibd_writes_reads_as_what_it_asks
# RC8 (afb95 r5 L1) the web server's file has no word of its own (red on logs_line_not_read Web)
el '            Source::Web => "web",' \
   '            Source::Web => "wp", // knife' \
   every_line_aibd_writes_reads_as_what_it_asks
# RC11 (18992 12-12) the administrators asked for in words the host does not read: the login card never
# opened on a real host (red on admins_line_not_read)
el '        EntryAsk::LoginAdmins => format!("entry site {c} login-admins"),' \
   '        EntryAsk::LoginAdmins => format!("login-admins {c}"), // knife' \
   every_line_aibd_writes_reads_as_what_it_asks
# RC9 (afb95 r5 N1) an empty push id made (red on push_id_shape)
eu '        let ok = s.len() == 32' \
   '        let ok = (s.len() == 32 || s.is_empty()) // knife' \
   only_a_push_id_as_the_ledger_keeps_it_is_one
# RC10 a number of lines the host refuses written (red on log_lines_past_max)
eu '            if !(1..=LOG_LINES_MAX).contains(lines) {' \
   '            if !(1..=LOG_LINES_MAX + 1).contains(lines) { // knife' \
   a_number_the_host_would_refuse_is_never_written
# RC12 (5b560 12-12) the host reads the login card's administrators line as nothing (red on login_card_line_not_read)
cc '        ["site", code, ref words @ ..] => {' \
   '        ["site", code, ref words @ ..] if words != ["login-admins"] => { // knife' \
   every_line_of_the_login_card_reads_as_what_it_asks
