#!/usr/bin/env bash
# aib-knives: os=unix
# SC1–SC6, GO1–GO5, GO7, TK1–TK3 (6770f; 3e53b OPINION-guide M10 + GO1–GO7; ebab8 11-28 09:54:
# GET /guide 7–15 s; DECISION-guide-nonblocking-ebab8-1128 §二 2–3, §六, §七-1): a signature is
# checked once per file and kept only while the file is the same (size, write time, inode /
# device / ctime on unix, creation / write time on Windows; a seat open also its content's
# SHA-256), a yes for ten minutes, a no for 30 seconds, a check with no answer never; codesign
# runs bounded in its own group; the guide's look never waits for a signature (checking, one
# background look at a time) and an unknown fact is never done and never a button; /version
# asks the keychain off the runtime and keeps a yes for a minute. Each, broken, turns its own
# test red and still builds under -D warnings. Run from the repo root.
# GO6 (security warnings shown with "don't remind again" on) is layer 3 (guide record), not here.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
km() { python3 -I scripts/knife.py crates/aibd/src/provider_fetch/maker.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
kp() { python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
kg() { python3 -I scripts/knife.py crates/aibd/src/guide.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
kw() { python3 -I scripts/knife.py crates/aibd/src/workspace.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# SC1 the same file again starts the check again (no cache)
km '    (*s == *now_stamp && fresh).then_some(*got)' '    (*s == *now_stamp && fresh && false).then_some(*got) // knife' provider_fetch::maker::tests::a_signature_is_checked_once_per_file_until_it_changes
# SC2 a changed or replaced file keeps the old answer
km '    (*s == *now_stamp && fresh).then_some(*got)' '    (fresh || *s == *now_stamp).then_some(*got) // knife' provider_fetch::maker::tests::a_signature_is_checked_once_per_file_until_it_changes
# SC3 a yes is kept past ten minutes
km '        age < SIG_TTL' '        age < SIG_TTL * 1000 // knife' provider_fetch::maker::tests::a_signature_is_checked_once_per_file_until_it_changes
# SC4 a no is kept past 30 seconds
km '        age < NO_TTL' '        age < NO_TTL * 1000 // knife' provider_fetch::maker::tests::a_signature_is_checked_once_per_file_until_it_changes
# SC6 a check with no answer (killed at its bound) is kept
km '    if got != Err(ERR_UNCHECKED) && stamp().as_ref() == Some(&before) {' '    if (got != Err(ERR_UNCHECKED) || got.is_err()) && stamp().as_ref() == Some(&before) { // knife' provider_fetch::maker::tests::a_signature_is_checked_once_per_file_until_it_changes
# SC5 a seat open shares the look's answers (the weak key)
km '            "mac_team_open",' '            "mac_team_look", // knife' provider_fetch::maker::tests::a_signature_is_checked_once_per_file_until_it_changes
# GO1 (3e53b M10) the content is left out of a seat open's key: a file rewritten in place with its time put back keeps the old answer
km '    s.sha = Some(h.finalize().into());' '    s.sha = Some(h.finalize().into()).filter(|_: &[u8; 32]| false); // knife' provider_fetch::maker::tests::a_file_rewritten_in_place_with_its_time_put_back_is_checked_again_at_open
# GO7 codesign is not its own group: at the bound only codesign is killed, a child it left runs on
km '        .process_group(0);' '        .arg0("/usr/bin/codesign"); // knife' provider_fetch::maker::tests::codesign_is_bounded_and_killed_with_its_group
# GO7b a codesign killed at its bound is a no (kept, and shown as unsigned)
km '        None => Err(ERR_UNCHECKED),' '        None => Err("not_trusted"), // knife' provider_fetch::maker::tests::codesign_is_bounded_and_killed_with_its_group
# GO2 two reads at once start two checks
kp '    if flag.swap(true, Ordering::AcqRel) {' '    if flag.swap(true, Ordering::AcqRel) && false { // knife' session_policy_setup::tests::two_reads_at_once_start_one_check
# GO2b the single-flight flag is never freed (one check ever, or none after a panic)
kp '            self.0.store(false, Ordering::Release);' '            self.0.store(true, Ordering::Release); // knife' session_policy_setup::tests::two_reads_at_once_start_one_check
# GO3 a signature not known yet is a failure (unsigned)
kp '        Kind::Native => sign(name, &real)?.map_err(|why| (LookKind::Unsigned, why)),' '        Kind::Native => sign(name, &real).unwrap_or(Err("checking".into())).map_err(|why| (LookKind::Unsigned, why)), // knife' session_policy_setup::tests::a_signature_not_known_yet_is_checking_not_a_failure_and_not_a_pass
# GO5 a signature not known yet is a pass
kp '        Kind::Native => sign(name, &real)?.map_err(|why| (LookKind::Unsigned, why)),' '        Kind::Native => sign(name, &real).unwrap_or(Ok(None)).map_err(|why| (LookKind::Unsigned, why)), // knife' session_policy_setup::tests::a_signature_not_known_yet_is_checking_not_a_failure_and_not_a_pass
# GO3b the guide's quick look waits for codesign
kp '    look_in_with(name, dirs, cfg!(windows), &signed_cached)' '    look_in_with(name, dirs, cfg!(windows), &|n, r| Some(signed(n, r))) // knife' session_policy_setup::tests::the_quick_look_reads_the_kept_look_answer_only
# GO4 a claude being checked carries a button
kg '        step("claude", None, CHECKING, None)' '        step("claude", None, CHECKING, Some("provider_install")) // knife' guide::tests::a_fact_not_known_yet_is_neither_done_nor_a_button
# GO5b a claude being checked is shown done
kg '        step("claude", None, CHECKING, None)' '        step("claude", Some(true), CHECKING, None) // knife' guide::tests::a_fact_not_known_yet_is_neither_done_nor_a_button
# GO4b a store that cannot say sends the person to open Claude
kg '        None => step("first", None, "source_error", None),' '        None => step("first", Some(false), "source_error", Some("start_claude")), // knife' guide::tests::each_step_follows_what_was_read
# GO4c a host list that cannot be read sends the person to add a host
kg '        None => step("host_add", None, "source_error", None),' '        None => step("host_add", Some(false), "source_error", Some("add_host")), // knife' guide::tests::a_fact_not_known_yet_is_neither_done_nor_a_button
# TK1 the keychain is asked on every read
kw '    if fresh {' '    if fresh && false { // knife' workspace::tests::a_stored_token_is_asked_once_a_minute_and_a_missing_one_every_time
# TK2 a missing token is kept (a login just made is not seen)
kw '        m.remove(key);' '        m.insert(key.to_owned(), now); // knife' workspace::tests::a_stored_token_is_asked_once_a_minute_and_a_missing_one_every_time
# TK3 /version asks on the runtime
kw '    let mut body = match tokio::task::spawn_blocking(move || version_body(dgrs, &policy)).await {' '    let mut body = match Ok::<_, tokio::task::JoinError>(version_body(dgrs, &policy)) { // knife' workspace::tests::a_stored_token_is_asked_once_a_minute_and_a_missing_one_every_time
# GO7c codesign stays in the background tier (throttled I/O: 7-12 s against 2 s)
km '    aib_sys::background::foreground_child(&mut c);' '    let _ = &mut c; // knife' provider_fetch::maker::tests::codesign_is_bounded_and_killed_with_its_group
echo "sig-cache knives: 22/22 bite"
