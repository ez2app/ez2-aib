#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# HK1-HK8, HK19, HL1-HL7, HL10-HL12, HL15-HL17, IO1-IO6 (6770f 12-02, ebab8 13:14 乙 / 13:24; 3e53b 12:53 二-四, f163c 13:14): the health block is let out of the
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
st '        .any(|want| body.len() == want.len() && body.iter().zip(want).all(|(a, b)| a == b))' \
   '        .any(|want| body.iter().zip(want).take(3).all(|(a, b)| a == b)) // knife' \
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
# HL1-HL7 (6770f 12-02 21:3x; ebab8 21:26 甲, c2f0b / 3e53b 21:2x): the health block may keep one access log,
# word for word (one path, one size, three kept, one mode, json); no other log anywhere, the white-label snippet included
# HL1 the log block's lines not compared (another output, format, size, a line more or less get through)
st '        .any(|want| body.len() == want.len() && body.iter().zip(want).all(|(a, b)| a == b))' \
   '        .any(|want| { fn out<'"'"'a>(v: &[&'"'"'a str]) -> Vec<&'"'"'a str> { let mut s = false; v.iter().copied().filter(|l| { if *l == "\tlog {" { s = true; } let k = !s; if s && *l == "\t}" { s = false; } k }).collect() } let w: Vec<&str> = want.iter().map(String::as_str).collect(); out(body) == out(&w) }) // knife' \
   the_health_block_keeps_one_access_log_of_one_shape_and_no_other_log_is_let_in
# HL2 the output line read by its first words only (another path gets through)
st '        .any(|want| body.len() == want.len() && body.iter().zip(want).all(|(a, b)| a == b))' \
   '        .any(|want| body.len() == want.len() && body.iter().zip(want).all(|(a, b)| a == b || (a.starts_with("\t\toutput file ") && b.starts_with("\t\toutput file ")))) // knife' \
   the_health_block_keeps_one_access_log_of_one_shape_and_no_other_log_is_let_in
# HL3 a log outside the health block (the white-label snippet, the global options, a site) not looked for
st '    if caddyfile.lines().filter(|l| is_log_line(l)).count() > health_log {' \
   '    if false && caddyfile.lines().filter(|l| is_log_line(l)).count() > health_log { // knife' \
   the_health_block_keeps_one_access_log_of_one_shape_and_no_other_log_is_let_in
# HL4 a bare `log` line not taken for a log
st '    t == "log" || t.starts_with("log ") || t.starts_with("log\t")' \
   '    t.starts_with("log ") || t.starts_with("log\t") // knife' \
   the_health_block_keeps_one_access_log_of_one_shape_and_no_other_log_is_let_in
# HL5 the health block's log counted without the policy accepting the block
st '            if accepted && b.body.contains(&HEALTH_LOG[0]) {' \
   '            if b.body.contains(&HEALTH_LOG[0]) { // knife' \
   the_health_block_keeps_one_access_log_of_one_shape_and_no_other_log_is_let_in
# HL6 one log more let through beside the health block's
st '                health_log += 1;' \
   '                health_log += 2; // knife' \
   the_health_block_keeps_one_access_log_of_one_shape_and_no_other_log_is_let_in
# HL7 the apply writes the health block without its log
st '            for h in health_guarded_lines(true) {' \
   '            for h in health_guarded_lines(false) { // knife' \
   the_health_block_keeps_one_access_log_of_one_shape_and_no_other_log_is_let_in
# HL10 (6770f 12-03, 3e53b / c2f0b M2) a log already there looked at without its link count (a hard link to another file passes)
st '        "if [ -L \"$f\" ] || [ ! -f \"$f\" ] || [ \"$(stat -c '"'"'%u:%g %a %h'"'"' -- \"$f\")\" != \"{uid}:{gid} 640 1\" ]; then echo \"health log $f is not a plain file of {uid}:{gid}, 0640, one link; nothing was changed\" >&2; exit 1; fi"' \
   '        "if [ -L \"$f\" ] || [ ! -f \"$f\" ] || [ \"$(stat -c '"'"'%u:%g %a'"'"' -- \"$f\")\" != \"{uid}:{gid} 640\" ]; then echo \"health log $f is not a plain file of {uid}:{gid}, 0640, one link; nothing was changed\" >&2; exit 1; fi" // knife' \
   the_health_log_is_made_caddys_before_a_root_validate_and_only_when_kept
# HL11 the log made Caddy's for a configuration that keeps no health log
st '    caddyfile.contains(HEALTH_LOG_FILE).then(|| {' \
   '    Some(()).map(|_| { let _ = caddyfile; // knife' \
   the_health_log_is_made_caddys_before_a_root_validate_and_only_when_kept
# HL12 (6770f 12-03, 3e53b / c2f0b M1) the missing log made by root instead of Caddy's user
st '            "f={HEALTH_LOG_FILE}; u=$(id -u {u}) && g=$(id -g {u}) || {{ echo \"no {u} account in the entry; nothing was changed\" >&2; exit 1; }}; if [ ! -e \"$f\" ] && [ ! -L \"$f\" ]; then runuser -u {u} -- sh -c '"'"'umask 037; : >> \"$1\"'"'"' sh \"$f\" || exit 1; fi; {}",' \
   '            "f={HEALTH_LOG_FILE}; u=$(id -u {u}) && g=$(id -g {u}) || {{ echo \"no {u} account in the entry; nothing was changed\" >&2; exit 1; }}; if [ ! -e \"$f\" ] && [ ! -L \"$f\" ]; then sh -c '"'"'umask 037; : >> \"$1\"'"'"' sh \"$f\" || exit 1; fi; {}", // knife' \
   the_health_log_is_made_caddys_before_a_root_validate_and_only_when_kept
# HL15 (c2f0b N2, 12-03) a log already there looked at through its link (no -L refusal and stat following the link)
st '        "if [ -L \"$f\" ] || [ ! -f \"$f\" ] || [ \"$(stat -c '"'"'%u:%g %a %h'"'"' -- \"$f\")\" != \"{uid}:{gid} 640 1\" ]; then echo \"health log $f is not a plain file of {uid}:{gid}, 0640, one link; nothing was changed\" >&2; exit 1; fi"' \
   '        "if [ ! -f \"$f\" ] || [ \"$(stat -L -c '"'"'%u:%g %a %h'"'"' -- \"$f\")\" != \"{uid}:{gid} 640 1\" ]; then echo \"health log $f is not a plain file of {uid}:{gid}, 0640, one link; nothing was changed\" >&2; exit 1; fi" // knife' \
   the_health_log_is_made_caddys_before_a_root_validate_and_only_when_kept
# HL16 (pv15, c2f0b c1355 N1) the owner compared by name again (two unnamed uids both print UNKNOWN)
st '        "if [ -L \"$f\" ] || [ ! -f \"$f\" ] || [ \"$(stat -c '"'"'%u:%g %a %h'"'"' -- \"$f\")\" != \"{uid}:{gid} 640 1\" ]; then echo \"health log $f is not a plain file of {uid}:{gid}, 0640, one link; nothing was changed\" >&2; exit 1; fi"' \
   '        "if [ -L \"$f\" ] || [ ! -f \"$f\" ] || [ \"$(stat -c '"'"'%U:%G %a %h'"'"' -- \"$f\")\" != \"{uid}:{gid} 640 1\" ]; then echo \"health log $f is not a plain file of {uid}:{gid}, 0640, one link; nothing was changed\" >&2; exit 1; fi" // knife' \
   the_health_log_is_made_caddys_before_a_root_validate_and_only_when_kept
# HL17 (pv15) no caddy account in the entry and the look goes on with empty numbers
st '            "f={HEALTH_LOG_FILE}; u=$(id -u {u}) && g=$(id -g {u}) || {{ echo \"no {u} account in the entry; nothing was changed\" >&2; exit 1; }}; if [ ! -e \"$f\" ] && [ ! -L \"$f\" ]; then runuser -u {u} -- sh -c '"'"'umask 037; : >> \"$1\"'"'"' sh \"$f\" || exit 1; fi; {}",' \
   '            "f={HEALTH_LOG_FILE}; u=$(id -u {u}) && g=$(id -g {u}) || true; if [ ! -e \"$f\" ] && [ ! -L \"$f\" ]; then runuser -u {u} -- sh -c '"'"'umask 037; : >> \"$1\"'"'"' sh \"$f\" || exit 1; fi; {}", // knife' \
   the_health_log_is_made_caddys_before_a_root_validate_and_only_when_kept
# IO1 (pv15, 3e53b L1 on 50924f2047) an import of a file or a glob not a finding
st '    if imports_outside(caddyfile) {' \
   '    if false && imports_outside(caddyfile) { // knife' \
   an_import_of_anything_but_a_snippet_of_the_file_is_a_finding
# IO2 any name taken for a snippet of the file
st '        !defined.contains(&target) && target != CF_ONLY && target != HEALTH_SRC' \
   '        defined.is_empty() && target != CF_ONLY && target != HEALTH_SRC // knife' \
   an_import_of_anything_but_a_snippet_of_the_file_is_a_finding
# IO3 a word that only begins with import taken for an import
st '        if !(rest.is_empty() || rest.starts_with(char::is_whitespace)) {' \
   '        if !(rest.is_empty() || true) { // knife' \
   an_import_of_anything_but_a_snippet_of_the_file_is_a_finding
# IO4 (c2f0b / f163c L1, 17f2b2fe81) the definition read strictly again (only `(name) {`)
st '    (!name.is_empty() && !name.contains(char::is_whitespace) && after.trim() == "{").then_some(name)' \
   '    (!name.is_empty() && !name.contains(char::is_whitespace) && after == " {").then_some(name) // knife' \
   an_import_of_anything_but_a_snippet_of_the_file_is_a_finding
# IO5 a comment after the definition breaks it
st '    let t = t.split_once('"'"'#'"'"').map_or(t, |(code, _)| code).trim_end();' \
   '    let t = t.split_once('"'"'\u{0}'"'"').map_or(t, |(code, _)| code).trim_end(); // knife' \
   an_import_of_anything_but_a_snippet_of_the_file_is_a_finding
# IO6 a quoted snippet name taken for a file
st '            .trim_matches('"'"'"'"'"');' \
   '            ; // knife' \
   an_import_of_anything_but_a_snippet_of_the_file_is_a_finding
