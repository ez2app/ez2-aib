#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SF1-SF18 + SF1b (6770f 12-02, plan A, ebab8 10:07 / 10:28, 3e53b 10:08): go-live step 0 refuses until every platform block
# takes only Cloudflare, read as Caddy adapts the file (each host route reaches the guard first, a route with no host
# only drops, no forgeable source), leaving out only blocks whose every name is a live own domain's (its row live and
# its site-domains record there); the entry's read-back names what it cannot read; shield apply puts the old file back
# when the read-back is not guarded; a new site goes before the catch-all. Each knife must turn its test red.
# Run from the repo root.
set -eo pipefail
set -eu
sf() { python3 -I scripts/knife.py crates/aib-cloud-host/src/owndomain_entry.rs "$1" "$2" \
         --expect-fail "owndomain_entry::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "owndomain_entry::tests::$3"; }
sl() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sitelive.rs "$1" "$2" \
         --expect-fail "sitelive::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "sitelive::tests::$3"; }
sw() { python3 -I scripts/knife.py crates/aib-cloud-host/src/site_operation_worker.rs "$1" "$2" \
         --expect-fail "site_operation_worker::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "site_operation_worker::tests::$3"; }
# SF1 a guard with fewer ranges than the dated list counts
sf '            == Some(&want)' \
   '            != Some(&want).filter(|_| false) // knife' \
   step0_refuses_every_way_round_the_guard
# SF1b a guard whose ranges are not the dated list (one fewer) counts: only its abort is compared (f163c 11:25 L: its own knife for step0_range_short)
sf '            == Some(&want)' \
   '            .is_some_and(|r| r.get("handle") == want.get("handle")) // knife' \
   step0_refuses_every_way_round_the_guard
# SF2 a host route with another matcher beside the host counts as guarded
sf '    if !only_host || sub.get("handler").and_then(Value::as_str) != Some("subroute") {' \
   '    if !(only_host || true) || sub.get("handler").and_then(Value::as_str) != Some("subroute") { // knife' \
   step0_refuses_every_way_round_the_guard
# SF3 the guard behind a matcher of its own counts
sf '        if r.get("match").is_some() {' \
   '        if r.get("match").is_some() && r.is_null() { // knife' \
   step0_refuses_every_way_round_the_guard
# SF4 any handler before the guard counts as the guard
sf '            if is_guard(h) {' \
   '            if is_guard(h) || h.get("handler").is_some() { // knife' \
   step0_refuses_every_way_round_the_guard
# SF5 a handler that answers before the guard counts as quiet
sf '                .is_some_and(|n| QUIET_HANDLERS.contains(&n));' \
   '                .is_some_and(|n| QUIET_HANDLERS.contains(&n) || !n.is_empty()); // knife' \
   step0_refuses_every_way_round_the_guard
# SF6 a route with no host may answer
sf '                if !abort_only(route) {' \
   '                if !abort_only(route) && route.is_null() { // knife' \
   step0_refuses_every_way_round_the_guard
# SF7 a block with one own-domain name among others is left out
sf '            if hosts.iter().all(|h| exempt_hosts.iter().any(|e| e == h)) {' \
   '            if hosts.iter().any(|h| exempt_hosts.iter().any(|e| e == h)) { // knife' \
   step0_reads_the_guard_as_caddy_adapts_it
# SF8 a proxy_protocol listener passes
sf '        .any(|v| v.get("wrapper").and_then(Value::as_str) == Some("proxy_protocol"))' \
   '        .any(|v| v.get("wrapper").and_then(Value::as_str) == Some("proxy_protocol_")) // knife' \
   step0_refuses_every_way_round_the_guard
# SF9 trusted_proxies passes
sf '    if all.iter().any(|v| v.get("trusted_proxies").is_some()) {' \
   '    if all.iter().any(|v| v.get("trusted_proxies_").is_some()) { // knife' \
   step0_refuses_every_way_round_the_guard
# SF10 nothing read passes
sf '        out.push("no_http_servers".to_owned());' \
   '        // knife' \
   step0_refuses_every_way_round_the_guard
# SF11 an adapt output that could not be read passes
sl '        None => out.push("adapt unreadable".to_owned()),' \
   '        None => {} // knife' \
   shield_check_names_blocks_and_never_passes_what_it_could_not_read
# SF12 a read-back that lost the guard is kept
sl '    if back != planned || !left.is_empty() {' \
   '    if back.is_empty() && !left.is_empty() { // knife' \
   shield_apply_puts_the_old_file_back_when_it_does_not_hold
# SF13 a new site goes after the catch-all
sl '    if caddyfile.matches(catchall).count() == 1 {' \
   '    if caddyfile.matches(catchall).count() == 99 { // knife' \
   a_new_block_goes_before_the_catch_all
# SF14 go-live goes on although step 0 named blocks
sw '    let left = does.shielded(&own);' \
   '    let left: Vec<String> = { let _ = does.shielded(&own); Vec::new() }; // knife' \
   golive_never_succeeds_before_the_shield
# SF15 a live row without its site-domains record is left out
sw '    let own = |c: &gate::Ct| c.mark == gate::Mark::Live && has_record(&c.domain);' \
   '    let own = |c: &gate::Ct| c.mark == gate::Mark::Live && (has_record(&c.domain) || !c.site.is_empty()); // knife' \
   golive_step0_leaves_out_only_live_own_domains
# SF16 a waiting row with a record is left out
sw '    let own = |c: &gate::Ct| c.mark == gate::Mark::Live && has_record(&c.domain);' \
   '    let own = |c: &gate::Ct| (c.mark == gate::Mark::Live || !c.site.is_empty()) && has_record(&c.domain); // knife' \
   golive_step0_leaves_out_only_live_own_domains
# SF17 a code also on a waiting or record-less row is left out (3e53b M1)
sw '                .all(|o| own(o) && o.domain == c.domain)' \
   '                .all(|o| o.domain == c.domain) // knife' \
   own_live_codes_need_every_row_of_the_code_to_agree
# SF18 a code also under another domain is left out (3e53b M1)
sw '                .all(|o| own(o) && o.domain == c.domain)' \
   '                .all(|o| own(o) && !o.domain.is_empty()) // knife' \
   own_live_codes_need_every_row_of_the_code_to_agree
