#!/usr/bin/env bash
# aib-knives: os=unix   # SF12's link test is cfg(unix)
# SF1–SF32 (6770f 11-28, IFACE-site-first-6770f-1128 r1; 3e53b 22:1x pre-read M1 / L1–L3): the signed
# open-a-site sheet's receipt is read as a hint only — a plain small file of its shape, under the sheet's
# parent domain, a private container address through a listed server — and the guide's host_handoff /
# site_first steps follow it and the table. Nothing connects, nothing is written. Each knife breaks one
# rule and turns its test red. Run from the repo root.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
# knife-anchors reads only $1..$9 of a function: one wrapper per file
sf() { python3 -I scripts/knife.py crates/aibd/src/site_receipt.rs "$1" "$2" --expect-fail "site_receipt::tests::$3" \
  -- cargo test -p aibd --locked --lib "site_receipt::tests::$3"; }
# SF1 the receipt's code is not the file's
sf '    if !code_ok(&r.code) || r.code != file_code {' '    if !code_ok(&r.code) || (r.code != file_code && false) { // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF2 a domain deeper than one label under the parent
sf '            .is_some_and(label_ok)' '            .is_some_and(|h| !h.is_empty()) // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF3 100.64/10 is taken as private (3e53b L2: a closed list)
sf '            o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168)' '            o[0] == 10 || o[0] == 100 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168) // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF4 a container not isolated is taken
sf '    if !(k.unprivileged && k.no_host_mount && k.limits && k.isolated) {' '    if !(k.unprivileged && k.no_host_mount && k.limits) { // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF5 another site's container name is taken
sf '    if c.name != r.code {' '    if c.name.is_empty() { // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF6 a sheet name that starts like an option
sf '        && s.as_bytes()[0].is_ascii_alphanumeric()' '        && !s.is_empty() // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF7 the container goes through a row that is not a server (the comparison is not closed)
sf '        .find(|h| h.kind == crate::managed_server::KIND && h.name == r.host)' '        .find(|h| h.name == r.host) // knife' a_container_goes_through_a_listed_server_only
# SF8 the container at the server's own address
sf '    if via.addr.parse::<IpAddr>().ok() == Some(ip) || via.addr == r.container.addr {' '    if via.addr.parse::<IpAddr>().ok() == Some(ip) && via.addr.is_empty() { // knife' a_container_goes_through_a_listed_server_only
# SF9 the container at this computer's address
sf '    crate::host_addr::host_ok(ip, own).map_err(|_| "container_addr")?;' '    crate::host_addr::host_ok(ip, &own[..0]).map_err(|_| "container_addr")?; // knife' a_container_goes_through_a_listed_server_only
# SF10 a receipt larger than 16 KB
sf 'pub const MAX_BYTES: u64 = 16 * 1024;' 'pub const MAX_BYTES: u64 = 16 * 1024 * 1024; // knife' the_receipts_are_plain_small_files_under_the_sheet_s_parent
# SF11 a receipt that is not a plain file is read
sf '    if !m.is_file() || m.len() > max {' '    if m.len() > max { // knife' the_receipts_are_plain_small_files_under_the_sheet_s_parent
# SF12 a receipts folder that is a link is followed
sf '        Ok(m) if !m.is_dir() => return Err("not_dir"),' '        Ok(m) if !m.is_dir() && !m.file_type().is_symlink() => return Err("not_dir"), // knife' a_link_is_never_followed
# SF13 more than 16 receipts
sf '    if names.len() > MAX_FILES {' '    if names.len() > MAX_FILES + 1 { // knife' the_receipts_are_plain_small_files_under_the_sheet_s_parent
# SF14 a parent of one label
sf '    if !parent_ok(s) {' '    if s.is_empty() { // knife' the_receipts_are_plain_small_files_under_the_sheet_s_parent
# SF15 a receipt off the table is skipped, not source_error
sf '            Err(_) => return ((None, "source_error", None), None, None),' '            Err(_) => continue, // knife' registered_is_the_same_container_through_the_same_server
# SF16 registered through another server
sf '            && h.via.as_deref() == Some(via.id.as_str())' '            && h.via.as_deref().is_some_and(|v| v == via.id || !v.is_empty()) // knife' registered_is_the_same_container_through_the_same_server
# SF17 registered with another host key
sf '            && h.hostkey == c.hostkey' '            && !h.hostkey.is_empty() // knife' registered_is_the_same_container_through_the_same_server
# SF18 a server row is a container to hand over
sf '        .filter(|h| h.kind == CONTAINER)' '        .filter(|h| !h.kind.is_empty()) // knife' registered_is_the_same_container_through_the_same_server
# SF19 a seat holding the container is not read
sf '    if assigned.iter().any(|id| containers.contains(&id.as_str())) {' '    if assigned.iter().any(|id| containers.contains(&id.as_str())) && false { // knife' both_steps_follow_the_shared_fixture
# SF20 no container and a receipt waiting: no button to register it
sf '            registrable.then_some("site_first_register"),' '            registrable.then_some("site_first_register").filter(|_| false), // knife' both_steps_follow_the_shared_fixture
# SF21 an archived seat's hosts count
sf '        if s.state != aib_store::ARCHIVED {' '        if !s.state.is_empty() { // knife' only_a_seat_not_archived_holds_a_host
# SF22 the site's address is not the receipt's domain
sf '            Some(format!("https://{}", r.domain)),' '            Some(format!("https://{}.invalid", r.domain)), // knife' both_steps_follow_the_shared_fixture
# SF23 the key note drops what an AI can change (3e53b M1)
sf '    "這是本機收據檔寫的,AI 也改得到;請跟你按開站簽核單時畫面印出的容器主機鑰匙指紋對一次";' '    "這是本機收據檔寫的;請跟你按開站簽核單時畫面印出的容器主機鑰匙指紋對一次"; // knife' the_notes_say_an_ai_can_change_the_receipt
# SF24 the guide's read starts a program
sf '    let rows = messages.managed_host_list().ok();' '    let rows = { let _ = std::process::Command::new("true"); messages.managed_host_list().ok() }; // knife' reading_starts_nothing_and_connects_nowhere
# SF25 (fc7f9 22:21) no code for the receipt waiting on its register
sf '            fit.first().map(|(r, _)| r.code.clone()),' '            fit.first().map(|(r, _)| r.code.clone()).filter(|_| false), // knife' both_steps_follow_the_shared_fixture
# SF26 (c2f0b / ebab8 22:28) Windows is sent to open a host seat that would not open
sf '    if !host_on && step.1 == "no_seat" {' '    if !host_on && step.1 == "no_seat" && false { // knife' both_steps_follow_the_shared_fixture
# SF27 not_yet_windows also hides a seat that is open or a container to register
sf '    if !host_on && step.1 == "no_seat" {' '    if !host_on && step.1 != "source_error" { // knife' registered_is_the_same_container_through_the_same_server
# SF28 (3e53b 22:58) a receipt for another tenant is a receipt
sf '    if r.tenant != TENANT {' '    if r.tenant.is_empty() { // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF29 a site code of capitals (aib-cloud-host makes [a-z0-9] only)
sf '            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())' '            .all(|b| b.is_ascii_alphanumeric()) // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF30 a site code of seven
sf '    s.len() == 8' '    s.len() >= 8 // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF31 a site code without its s-
sf '        && s.starts_with("s-")' '        && s.starts_with("s") // knife' a_receipt_out_of_shape_is_refused_field_by_field
# SF32 (3e53b 22:58) the row a container is registered under is its code alone
sf '    format!("{PREFIX}{}", r.code)' '    r.code.clone() // knife' registered_is_the_same_container_through_the_same_server
echo "site_first knives: 32/32 bite"
