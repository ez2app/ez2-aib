#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# FL1-FL15 (6770f 12-05, ebab8 12:57 / 13:05 甲 b, 3e53b CHECKLIST-shield-own-tls-file 3-4, 7): `edge shield --check
# --file - | /run/ez2-shield.XXXXXX` reads standard input or only a host file mktemp names that way (f163c N2; FL9
# went with it) whole (at most 1 MiB, not empty; else rc 3 with the
# word), checks that text, and has Caddy adapt a copy made in the edge container by mktemp + dd's standard input
# (never /dev/stdin), removed after; the live entry is not read; the output names the input with its sha256 and says
# the health policy is the live one. Each knife must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# FL1 adapt reads the live entry, not the copy
k sitelive.rs $'                    "--config",\n                    tmp,' \
  $'                    "--config",\n                    { let _ = tmp; CADDYFILE },' sitelive::tests::shield_check_text_reads_only_the_text_given
# FL2 adapt fed through /dev/stdin (S6 DRY r4's failure)
k sitelive.rs '        .run_input(&edge(&["dd", &of, "status=none"]), text.as_bytes())' \
  '        .run_input(&edge(&["dd", &of, "if=/dev/stdin", "status=none"]), text.as_bytes())' sitelive::tests::shield_check_text_reads_only_the_text_given
# FL3 the copy left in the container
k sitelive.rs '    let _ = runner.run(&edge(&["rm", "-f", "--", tmp]));' \
  '    let _ = (&edge(&["rm", "-f", "--", tmp]), &runner);' sitelive::tests::shield_check_text_reads_only_the_text_given
# FL4 the copy removed only when adapt went
k sitelive.rs '    let _ = runner.run(&edge(&["rm", "-f", "--", tmp]));' \
  '    if adapted.is_some() { let _ = runner.run(&edge(&["rm", "-f", "--", tmp])); }' sitelive::tests::shield_check_text_reads_only_the_text_given
# FL5 whatever mktemp says is taken as the copy's path
k sitelive.rs '        .is_some_and(|x| x.len() == 6 && x.bytes().all(|b| b.is_ascii_alphanumeric()))' \
  '        .is_some_and(|x| !x.is_empty())' sitelive::tests::shield_check_text_reads_only_the_text_given
# FL6 a text that did not adapt passes
k sitelive.rs '        None => out.push("adapt unreadable".to_owned()),' \
  '        None => {}' sitelive::tests::shield_check_text_reads_only_the_text_given
# FL7 any host file taken, not only one mktemp /run/ez2-shield.XXXXXX names (f163c N2)
k edgecmd.rs '    (p == "-" || crate::sitelive::shield_temp_shaped(p)).then_some(p)' \
  '    (p == "-" || p.starts_with('"'"'/'"'"')).then_some(p)' edgecmd::tests::shield_check_file_input_and_result
# FL8 anything starting with `-` taken as standard input
k edgecmd.rs '    (p == "-" || crate::sitelive::shield_temp_shaped(p)).then_some(p)' \
  '    (p.starts_with('"'"'-'"'"') || crate::sitelive::shield_temp_shaped(p)).then_some(p)' edgecmd::tests::shield_check_file_input_and_result
# FL10 more than 1 MiB cut and checked instead of refused
k edgecmd.rs '    if n as u64 > SHIELD_FILE_MAX {' '    if n as u64 > SHIELD_FILE_MAX + 1 {' edgecmd::tests::shield_check_file_input_and_result
# FL11 an empty input checked
k edgecmd.rs '    if buf.iter().all(u8::is_ascii_whitespace) {' '    if buf.is_empty() && false {' edgecmd::tests::shield_check_file_input_and_result
# FL12 a FIFO on the host read (as empty) instead of refused
k edgecmd.rs '        if !f.metadata().map_err(|_| "file_unreadable")?.is_file() {' \
  '        if f.metadata().map_err(|_| "file_unreadable")?.is_symlink() {' edgecmd::tests::shield_check_file_input_and_result
# FL13 the output does not name the input
k edgecmd.rs '        json!({ "check": "edge shield", "file": from, "ok": left.is_empty(), "found": left,' \
  '        json!({ "check": "edge shield", "file": "", "ok": left.is_empty(), "found": left,' edgecmd::tests::shield_check_file_input_and_result
# FL14 the sha256 not of the bytes read
k edgecmd.rs '"sha256": hex_sha256(text.as_bytes()) }),' '"sha256": hex_sha256(b"") }),' edgecmd::tests::shield_check_file_input_and_result
# FL15 a link on the host followed to the file it names (3e53b N1)
k edgecmd.rs '            .custom_flags(nix::libc::O_NONBLOCK | nix::libc::O_NOFOLLOW)' \
  '            .custom_flags(nix::libc::O_NONBLOCK)' edgecmd::tests::shield_check_file_input_and_result
