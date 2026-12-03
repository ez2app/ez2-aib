#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# HK9-HK18, HK20-HK24, HL8-HL9, HL13-HL14 (6770f 12-02, ebab8 13:14 乙; 3e53b, f163c 13:02 / 13:14): the health policy is read only from a root
# file nobody else writes, not through a link, not too large; the health folder holds one root file of the health
# name; Caddy's reading of the health block is let through only behind the policy's readers and in the health
# shape; the shield writes the health block only when its folder is as it may be. Each knife must turn its test red.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# HK9 a policy file others may write
k healthpolicy.rs '        kind_ok && m.uid() == owner_uid && m.mode() & 0o022 == 0' \
  '        kind_ok && m.uid() == owner_uid // knife' \
  healthpolicy::tests::the_policy_file_is_read_only_the_trusted_way
# HK10 the policy read through a link
k healthpolicy.rs '    let before = std::fs::symlink_metadata(path).ok()?;' \
  '    let before = std::fs::metadata(path).ok()?; // knife' \
  healthpolicy::tests::the_policy_file_is_read_only_the_trusted_way
# HK11 no size cap that holds
k healthpolicy.rs 'pub const MAX_BYTES: u64 = 4096;' \
  'pub const MAX_BYTES: u64 = 1 << 20; // knife' \
  healthpolicy::tests::the_policy_file_is_read_only_the_trusted_way
# HK12 more than one file in the health folder
k healthpolicy.rs '    if rest.len() != 1 {' \
  '    if rest.len() > 2 { // knife' \
  healthpolicy::tests::the_health_folder_holds_one_root_file_of_the_right_name
# HK13 a link in the health folder
k healthpolicy.rs '            ["l", ..] => out.push("health_dir entry_link".to_owned()),' \
  '            ["l", ..] => {} // knife' \
  healthpolicy::tests::the_health_folder_holds_one_root_file_of_the_right_name
# HK14 Caddy's reading: a listing let through
k owndomain_entry.rs '            Some("file_server") => !o.contains_key("browse"),' \
  '            Some("file_server") => true, // knife' \
  owndomain_entry::tests::step0_reads_the_health_route_only_with_the_policy_and_its_shape
# HK15 Caddy's reading: any handler let through (a proxy)
k owndomain_entry.rs '            Some(_) => false,' \
  '            Some(_) => true, // knife' \
  owndomain_entry::tests::step0_reads_the_health_route_only_with_the_policy_and_its_shape
# HK16 Caddy's reading: the health route taken without its readers' guard in front
k owndomain_entry.rs '    if !guarded_route_by(route, &|h| is_health_guard(h, p)) {' \
  '    if !guarded_route_by(route, &|h| is_health_guard(h, p)) && false { // knife' \
  owndomain_entry::tests::step0_reads_the_health_route_only_with_the_policy_and_its_shape
# HK17 Caddy's reading: the health name checked as a platform route even with the policy
k owndomain_entry.rs '            if let Some(p) = health.filter(|p| hosts == [p.name.as_str()]) {' \
  '            if let Some(p) = health.filter(|_| false) { // knife' \
  owndomain_entry::tests::step0_reads_the_health_route_only_with_the_policy_and_its_shape
# HK18 the shield writes the health block without reading its folder
k sitelive.rs '    if health.is_some() && has_keep(&planned) {' \
  '    if false { // knife' \
  sitelive::tests::shield_apply_keeps_the_health_block_only_for_its_readers
# HK20 (f163c M1, 3e53b 13:50 一) a name under a platform zone taken as the health name
k healthpolicy.rs '            .any(|z| name == z || name.ends_with(&format!(".{z}")))' \
  '            .any(|z| name == z) // knife' \
  healthpolicy::tests::the_health_name_is_no_platform_name
# HK21 (f163c nit) Caddy's reading: another kind of matcher (expression) let through
k owndomain_entry.rs '            "host" | "path" => true,' \
  '            "host" | "path" | "expression" => true, // knife' \
  owndomain_entry::tests::step0_reads_the_health_route_only_with_the_policy_and_its_shape
# HK22 (ebab8 14:07, 6770f 14:1x 甲) the health folder taken from an owner other than root or caddy
k healthpolicy.rs '        ["d", owner, m, n] if *n == health && DIR_OWNERS.contains(owner) => {' \
  '        ["d", owner, m, n] if *n == health && (DIR_OWNERS.contains(owner) || true) => { // knife' \
  healthpolicy::tests::the_health_folder_holds_one_root_file_of_the_right_name
# HK23 (ebab8 14:07) a health file name of another length than the 24 hex digits the host writes
k healthpolicy.rs "        .is_some_and(|c| c.len() == 24 && c.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))" \
  "        .is_some_and(|c| c.len() >= 6 && c.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))) // knife" \
  healthpolicy::tests::the_health_folder_holds_one_root_file_of_the_right_name
# HK24 (3e53b 132a85d989 L1) no platform zones read taken as every name being outside them
k healthpolicy.rs '    !zones.is_empty()' \
  '    (zones.is_empty() || true) // knife' \
  healthpolicy::tests::the_health_name_is_no_platform_name
# HL8-HL9 (6770f 12-03, 90856 10:3x caddy v2.11.9): a root `caddy validate` makes a missing health log root's and every
# reload after it is refused; both entry writers make the log Caddy's before they validate
# HL8 the go-live / shield writer validates without making the log Caddy's first
k sitelive.rs '    if let Some(prep) = aib_cloud::shield::health_log_prepare(text) {' \
  '    if let Some(prep) = None::<String> { // knife' \
  sitelive::tests::the_entry_writer_makes_the_health_log_caddys_before_it_validates
# HL9 the site-create / archive / removal writer validates without making the log Caddy's first
k probe.rs '    if let Some(prep) = aib_cloud::shield::health_log_prepare(text) {' \
  '    if let Some(prep) = None::<String> { // knife' \
  probe::tests::the_health_log_is_made_caddys_before_the_entry_is_validated
# HL13-HL14 (c2f0b N1, 12-03) a validate run before the log is made Caddy's (the prep kept, but too late)
# HL13 the go-live / shield writer
k sitelive.rs "    // the health log made Caddy's before a root validate can make it root's (90856 12-03)" \
  '    let _ = runner.run(&edge(&["caddy", "validate", "--config", CADDYFILE_NEW])); // knife' \
  sitelive::tests::the_entry_writer_makes_the_health_log_caddys_before_it_validates
# HL14 the site-create / archive / removal writer
k probe.rs "    // the health log made Caddy's before a root validate can make it root's (90856 12-03)" \
  '    let _ = call(EdgeCall::Run(&["exec", EDGE_CT, "--", "caddy", "validate", "--config", CADDYFILE], 30)); // knife' \
  probe::tests::the_health_log_is_made_caddys_before_the_entry_is_validated
