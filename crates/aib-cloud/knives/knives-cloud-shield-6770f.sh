#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# SH1-SH27 (6770f 12-02, plan A, ebab8 10:07 / 10:28, 3e53b 10:08): the text check of the entry file names every
# platform block without the Cloudflare-only guard (one missing = refused), a wildcard name, an unmarked site, the
# snippet missing / different / after a site, the catch-all not last once, and words that make the source forgeable;
# guard_blocks wraps every platform block but a live own domain's and leaves guarded ones alone. SH14-SH23 (3e53b
# e17b31fbf3 M1 / L2): a live own domain's block is left out only under the names the tables give it (domain, or
# domain and www.domain), a code given twice is not; braces inside the route never close it early or stay open.
# OW1-OW8, OW13-OW14 (6770f 12-04, ANS-s6-platform-block, ebab8 21:45 / 21:47 / 23:2x, 3e53b 21:46): a block under `# ez2:own <name>`
# is the platform's own: guarded shape required, every name on the platform list (a wildcard only *.<listed>),
# never unmarked; a customer's wildcard stays refused; edge domain add sees its names; a block never runs into it.
# OT1-OT8 (6770f 12-05, ebab8 13:05 甲, 3e53b CHECKLIST-shield-own-tls-file): an own block may have exactly one line
# `\ttls /etc/caddy/<dir>/origin.crt /etc/caddy/<dir>/origin.key` before the white-label import, <dir> [a-z0-9-]{1,32} and
# the same twice; a second tls line, another shape or place, or the same line in a customer's block is refused.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sh() { python3 -I scripts/knife.py crates/aib-cloud/src/shield.rs "$1" "$2" --expect-fail "shield::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "shield::tests::$3"; }
# OW: another file of the crate ($1 = file under crates/aib-cloud/src, $4 = module::tests::name)
cl() { python3 -I scripts/knife.py "crates/aib-cloud/src/$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aib-cloud --locked --lib "$4"; }
# SH1 the guard not the route's first line still counts as guarded
sh '        if *g == guard && inner.iter().all(|l| l.starts_with("\t\t") || l.is_empty()));' \
   '        if (*g == guard || g.starts_with("\t\t")) && inner.iter().all(|l| l.starts_with("\t\t") || l.is_empty())); // knife' \
   one_block_without_the_guard_is_named
# SH2 something answering between two routes, at the site level, still counts as guarded
sh '        if *g == guard && inner.iter().all(|l| l.starts_with("\t\t") || l.is_empty()));' \
   '        if *g == guard && inner.iter().all(|l| l.starts_with('"'"'\t'"'"') || l.is_empty())); // knife' \
   one_block_without_the_guard_is_named
# SH3 a snippet with other ranges passes
sh '        (1, 1) => {}' \
   '        (_, 1) => {} // knife' \
   the_snippet_must_be_there_once_with_the_dated_ranges
# SH4 the snippet after a site passes
sh '        if snippet_at.is_some_and(|s| s > i) {' \
   '        if snippet_at.is_some_and(|s| s > i + 99) { // knife' \
   the_snippet_must_be_there_once_with_the_dated_ranges
# SH5 a wildcard block passes
sh "        if names.contains('*') && !own_ok {" \
   '        if names.contains("**") && !own_ok { // knife' \
   names_the_guard_cannot_cover_are_refused
# SH6 a site block without a marker passes
sh '            out.push(found(names, "unmarked_site"));' \
   '            let _ = names; // knife' \
   names_the_guard_cannot_cover_are_refused
# SH7 a refused word (trusted_proxies, proxy_protocol, client_ip, on_demand, tls internal) passes
sh '        if caddyfile.contains(word) {' \
   '        if caddyfile.contains(word) && word.is_empty() { // knife' \
   names_the_guard_cannot_cover_are_refused
# SH8 one platform block without the guard passes (missing one = refused)
sh '        if !guarded(&b.body) && !own_exempt(caddyfile, own_live, code, b.head) {' \
   '        if !guarded(&b.body) && own_exempt(caddyfile, own_live, code, b.head) { // knife' \
   one_block_without_the_guard_is_named
# SH9 a live own domain's block is checked like a platform block
sh '        if !guarded(&b.body) && !own_exempt(caddyfile, own_live, code, b.head) {' \
   '        if !guarded(&b.body) && !own_exempt(caddyfile, &[], code, b.head) { // knife' \
   one_block_without_the_guard_is_named
# SH10 the catch-all twice passes
sh '    let catchall_last = caddyfile.matches(CATCHALL_BLOCK).count() == 1' \
   '    let catchall_last = caddyfile.matches(CATCHALL_BLOCK).count() >= 1 // knife' \
   the_catch_all_is_the_last_block_once
# SH11 the catch-all before a site passes
sh '        && caddyfile.trim_end().ends_with(CATCHALL_BLOCK.trim_end());' \
   '        && !caddyfile.is_empty(); // knife' \
   the_catch_all_is_the_last_block_once
# SH12 guard_blocks leaves the platform's old blocks as they are
sh '        let platform = code.is_some_and(|c| !own_exempt(caddyfile, own_live, c, l.trim_end()));' \
   '        let platform = code.is_some_and(|c| !own_exempt(caddyfile, own_live, c, l.trim_end()) && c.is_empty()); // knife' \
   guard_blocks_wraps_old_blocks_and_keeps_their_lines
# SH13 guard_blocks wraps a block that is already guarded a second time
sh '        if platform && !guarded(&body) {' \
   '        if platform { // knife' \
   guard_blocks_wraps_old_blocks_and_keeps_their_lines
# SH14 a code the tables give twice is left out
sh '    let (Some((_, domain)), None) = (rows.next(), rows.next()) else {' \
   '    let (Some((_, domain)), _) = (rows.next(), rows.next()) else { // knife' \
   an_own_block_is_left_out_only_with_the_tables_names
# SH15 an own block with one more name, a platform name, is left out (ebab8 10:37)
sh '    names == [*domain] || names == [*domain, www.as_str()]' \
   '    names == [*domain] || (names.len() == 2 && !www.is_empty()) // knife' \
   an_own_block_is_left_out_only_with_the_tables_names
# SH16 a block with only the www name, or any one name, is left out
sh '    names == [*domain] || names == [*domain, www.as_str()]' \
   '    names.len() == 1 || names == [*domain, www.as_str()] // knife' \
   an_own_block_is_left_out_only_with_the_tables_names
# SH17 a name given twice after the pair is left out
sh '    names == [*domain] || names == [*domain, www.as_str()]' \
   '    names == [*domain] || names.starts_with(&[*domain, www.as_str()]) // knife' \
   an_own_block_is_left_out_only_with_the_tables_names
# SH18 a code the tables list is named block_not_guarded, not own_names_differ
sh '            let listed = own_live.iter().any(|(c, _)| *c == code);' \
   '            let listed = own_live.is_empty() && code.is_empty(); // knife' \
   an_own_block_is_left_out_only_with_the_tables_names
# SH19 the www name is not among the hosts Caddy's reading leaves out
sh '        out.push(alloc::format!("www.{d}"));' \
   '        // knife' \
   an_own_block_is_left_out_only_with_the_tables_names
# SH20 a brace that closes the route early passes
sh '            if depth < 0 {' \
   '            if depth < -99 { // knife' \
   a_route_closed_early_is_not_guarded
# SH21 a route left open passes
sh '    depth == 0' \
   '    depth >= 0 // knife' \
   a_route_closed_early_is_not_guarded
# SH22 a brace inside quotes counts
sh "                '\"' => quoted = !quoted," \
   "                '\"' => quoted = false, // knife" \
   a_route_closed_early_is_not_guarded
# SH23 guard_blocks leaves an own code's block with other names unguarded
sh '        let platform = code.is_some_and(|c| !own_exempt(caddyfile, own_live, c, l.trim_end()));' \
   '        let platform = code.is_some_and(|c| !own_exempt(caddyfile, own_live, c, "own.example")); // knife' \
   an_own_block_is_left_out_only_with_the_tables_names
# SH24 an own marker on two blocks is left out (f163c / ebab8 10:37)
sh '    if !marked_once(caddyfile, code) {' \
   '    if !marked_once(caddyfile, code) && code.is_empty() { // knife' \
   an_own_block_is_left_out_only_with_the_tables_names
# SH25 an own marker on two blocks is named own_names_differ, not own_marker_twice
sh '            } else if marked_once(caddyfile, code) {' \
   '            } else if !code.is_empty() { // knife' \
   an_own_block_is_left_out_only_with_the_tables_names
# SH26 a one-time block left in the file is not named (ebab8 10:47 / 10:48: one left behind is a finding)
sh '            out.push(found(code, "reach_left"));' \
   '            let _ = code; // knife' \
   a_reach_block_is_named_while_it_is_there
# SH27 a second one-time block goes on top of one left behind
sh "    if one.len() != 1 || block.starts_with('#') || !reach_left(caddyfile).is_empty() {" \
   "    if one.len() != 1 || block.starts_with('#') { // knife" \
   a_reach_block_is_named_while_it_is_there
# OW1 the mark is not read: the platform block is unmarked again and the whole entry refused
sh '            own = own_name(l);' \
   '            own = own_name(l).filter(|_| false);' a_platform_block_of_our_own_is_read_with_its_mark
# OW2 the platform block's wildcard is refused even with its names on the list
sh "        if names.contains('*') && !own_ok {" \
   "        if names.contains('*') {" a_platform_block_of_our_own_is_read_with_its_mark
# OW3 the platform block need not be guarded
sh '            if !own_guarded(&b.body) {' \
   '            if false && !own_guarded(&b.body) {' a_platform_block_of_our_own_is_read_with_its_mark
# OW4 names off the platform list are let through
sh '            if !own_ok {' \
   '            if false && !own_ok {' a_platform_block_of_our_own_is_read_with_its_mark
# OW5 a wildcard two levels deep under a listed domain is let through
sh "            Some(rest) => !rest.contains('*') && platform.iter().any(|p| p == rest)," \
   "            Some(rest) => crate::sitecreate::is_platform(rest, platform)," a_platform_block_of_our_own_is_read_with_its_mark
# OW6 a plain name off the platform list is let through
sh "            None => !n.contains('*') && platform.iter().any(|p| p == n)," \
   "            None => !n.contains('*')," a_platform_block_of_our_own_is_read_with_its_mark
# OW13 a plain name under a listed domain is let through (ebab8 23:2x: word for word only)
sh "            None => !n.contains('*') && platform.iter().any(|p| p == n)," \
   "            None => !n.contains('*') && crate::sitecreate::is_platform(n, platform)," a_platform_block_of_our_own_is_read_with_its_mark
# OW7 edge domain add does not see the platform block's names
cl edge.rs '        if line.starts_with(crate::shield::OWN_MARK) {' \
   '        if false && line.starts_with(crate::shield::OWN_MARK) {' edge::tests::add_refusals
# OW8 a site block whose brace is broken runs into the platform block
cl quarantine.rs '        t.starts_with("# site:") || t.starts_with(crate::shield::OWN_MARK)' \
   '        t.starts_with("# site:") || (false && t.starts_with(crate::shield::OWN_MARK))' quarantine::tests::block_ends_and_page_paths
# OW14 the names are read as Caddy's host matcher holds them (scheme and port taken off): http://ez2.page passes
sh "    let names: Vec<&str> = own_words(head);" \
   "    let names: Vec<&str> = { let _ = own_words(head); head_names(head) };" a_platform_block_of_our_own_is_read_with_its_mark
# OW17 an own site's block written for plain HTTP is left out as the own site (f163c r3 N2)
sh '            let w = w.strip_prefix("https://").unwrap_or(w);' \
   '            let w = w.split_once("://").map_or(w, |x| x.1);' an_own_block_is_left_out_only_with_the_tables_names
# OW18 an own site's block on another port is left out as the own site (f163c r3 N2)
sh "            (!w.contains(':') && !w.contains('/')).then_some(w)" \
   "            Some(w.rsplit_once(':').map_or(w, |x| x.0))" an_own_block_is_left_out_only_with_the_tables_names
# OT1 any tls line before the import counts (an e-mail, a block, a second argument)
sh '        [first, rest @ ..] if own_tls_line(first) => guarded(rest),' \
   '        [first, rest @ ..] if own_tls_line(first) || first.starts_with("\ttls") => guarded(rest),' \
   an_own_block_may_name_its_own_certificate_in_one_line
# OT2 a second tls line (or any line) after the first is let through
sh '        [first, rest @ ..] if own_tls_line(first) => guarded(rest),' \
   '        [first, rest @ ..] if own_tls_line(first) => own_guarded(rest),' \
   an_own_block_may_name_its_own_certificate_in_one_line
# OT3 the key in another folder than the certificate
sh '    dir_ok && key.strip_suffix("/origin.key") == Some(dir)' \
   '    dir_ok && key.ends_with("/origin.key")' \
   an_own_block_may_name_its_own_certificate_in_one_line
# OT4 an empty folder name
sh '    let dir_ok = (1..=32).contains(&dir.len())' \
   '    let dir_ok = (0..=32).contains(&dir.len())' \
   an_own_block_may_name_its_own_certificate_in_one_line
# OT5 any byte in the folder name (`.`, upper case, `/`)
sh $'        && dir\n            .bytes()' \
   $'        && dir.is_ascii() || dir\n            .bytes()' \
   an_own_block_may_name_its_own_certificate_in_one_line
# OT6 another root than /etc/caddy
sh '    let Some(rest) = l.strip_prefix("\ttls /etc/caddy/") else {' \
   '    let Some(rest) = l.strip_prefix("\ttls /etc/caddy/").or(l.strip_prefix("\ttls /etc/ssl/")) else {' \
   an_own_block_may_name_its_own_certificate_in_one_line
# OT7 a customer's block takes the own block's rule
sh '        if !guarded(&b.body) && !own_exempt(caddyfile, own_live, code, b.head) {' \
   '        if !own_guarded(&b.body) && !own_exempt(caddyfile, own_live, code, b.head) {' \
   an_own_block_may_name_its_own_certificate_in_one_line
# OT8 the own block read with the old rule only (the S6 candidate refused: positive control of the change)
sh '            if !own_guarded(&b.body) {' \
   '            if !own_guarded(&b.body) || !guarded(&b.body) {' \
   an_own_block_may_name_its_own_certificate_in_one_line
