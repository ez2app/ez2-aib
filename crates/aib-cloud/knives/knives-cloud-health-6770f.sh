#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# HK1-HK8, HK19 (6770f 12-02, ebab8 13:14 乙 / 13:24; 3e53b 12:53 二-四, f163c 13:14): the health block is let out of the
# cf-only guard only for the host policy's name, in the R5B shape, behind the policy's readers; the policy takes one
# name and only public single IPv4 addresses. Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
st() { python3 -I scripts/knife.py crates/aib-cloud/src/shield.rs "$1" "$2" --expect-fail "shield::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "shield::tests::$3"; }
# HK1 the marker counts on any name
st '                && health.is_some_and(|p| head_names(b.head) == [p.name.as_str()])' \
   '                && health.is_some() // knife' \
   the_keep_marker_never_vouches_for_itself
# HK2 the marker twice still lets one through
st '            let accepted = keeps == 1' \
   '            let accepted = keeps >= 1 // knife' \
   the_keep_marker_never_vouches_for_itself
# HK3 the health shape read by its first lines only (wider path, browse, proxy, root, no 404 get through)
st '    body.len() == want.len() && body.iter().zip(&want).all(|(a, b)| a == b)' \
   '    body.iter().zip(&want).take(3).all(|(a, b)| a == b) // knife' \
   the_keep_marker_never_vouches_for_itself
# HK4 a private, loopback or other special address taken as a reader
st '                if source_refused(a) || sources.iter().any(|x| x == s) {' \
   '                if (source_refused(a) && false) || sources.iter().any(|x| x == s) { // knife' \
   the_health_policy_takes_one_name_and_only_public_single_addresses
# HK5 a range wider than one address taken as a reader
st '                let a = s.strip_suffix("/32").and_then(crate::cfonly::v4)?;' \
   '                let a = Some(s.split('"'"'/'"'"').next().unwrap_or(s)).and_then(crate::cfonly::v4)?; // knife' \
   the_health_policy_takes_one_name_and_only_public_single_addresses
# HK6 a Cloudflare address taken as a reader
st '        || crate::cfonly::builtin_ranges().map_or(true, |rs| rs.iter().any(|r| r.holds(a)))' \
   '        || false // knife' \
   the_health_policy_takes_one_name_and_only_public_single_addresses
# HK7 the readers in the file not checked against the policy's
st '            caddyfile.matches(health_snippet(p).as_str()).count() != 1 || hs_heads != 1' \
   '            (caddyfile.matches(health_snippet(p).as_str()).count() != 1 && false) || hs_heads != 1 // knife' \
   the_keep_marker_never_vouches_for_itself
# HK8 the apply makes any block under the policy's name the health block, whatever it holds
st '        if health_name && !health_guarded(&body) && health_unguarded(&body) {' \
   '        if health_name && !health_guarded(&body) && (health_unguarded(&body) || true) { // knife' \
   the_keep_marker_never_vouches_for_itself
# HK19 (3e53b 13:50 一) the policy's name taken without the domain's shape (a brace, an upper case, one label)
st '            ["name", n] if name.is_none() && crate::edge::valid_domain(n) => {' \
   '            ["name", n] if name.is_none() => { // knife' \
   the_health_policy_takes_one_name_and_only_public_single_addresses
