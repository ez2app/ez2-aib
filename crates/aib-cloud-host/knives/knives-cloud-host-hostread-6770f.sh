#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# HR1-HR14 (6770f 12-05, SPEC-hostcap-reader r2; 3e53b r0 L1-L3 / N1, r1 N2, r2 L1 / N1; ebab8 01:10 / 01:15): the host
# capacity read and its note. A dangling link is no absent policy; a policy file others can write refuses; the note is
# one line per stop per ten minutes, never through a link, a folder others can write or past its size; platform CTs are
# not summed; a stuck /etc/pve read is noted as such; the plan stops with one word and no detail. Each knife must turn
# its own test red on the assertion. Run from the repo root.
set -eo pipefail
set -eu
hr() { python3 -I scripts/knife.py crates/aib-cloud-host/src/hostread.rs "$1" "$2" \
         --expect-fail "hostread::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "hostread::tests::$3"; }
sc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sitecreatecmd.rs "$1" "$2" \
         --expect-fail "sitecreatecmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "sitecreatecmd::tests::$3"; }
# HR1 a dangling link reads as no policy file, and turns the judgement off
hr '    match fs::symlink_metadata(path) {' \
   '    match fs::metadata(path) {' \
   a_dangling_link_is_no_absent_policy
# HR2 the same stop is noted on every call
hr '        if same && now.saturating_sub(at) < NOTE_EVERY_S {' \
   '        if false && same && now.saturating_sub(at) < NOTE_EVERY_S {' \
   the_note_is_one_line_per_stop_per_ten_minutes
# HR3 the note is written in a folder others can write
hr '        .is_ok_and(|m| m.file_type().is_dir() && m.uid() == want_uid && m.mode() & 0o022 == 0);' \
   '        .is_ok_and(|m| m.file_type().is_dir());' \
   the_note_is_not_written_where_it_could_be_bent
# HR4 the note follows a link
hr $'        .mode(0o640)\n        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)' \
   $'        .mode(0o640)\n        .custom_flags(nix::libc::O_NONBLOCK)' \
   the_note_is_not_written_where_it_could_be_bent
# HR5 the note grows past its size
hr $'        || m.len() > NOTE_MAX\n    {' \
   $'\n    {' \
   the_note_is_not_written_where_it_could_be_bent
# HR6 the platform's CTs are summed as well as kept in the reserve
hr '            if g.template || platform.contains(id) {' \
   '            if g.template || (false && platform.contains(id)) {' \
   guests_count_at_their_worst_and_only_on_the_pool
# HR7 a stuck /etc/pve read is noted as an ordinary unread
hr '        Some(Err(_)) if h.stuck => Some("pve_read_stuck"),' \
   '        Some(Err(_)) if false && h.stuck => Some("pve_read_stuck"),' \
   a_stuck_read_is_noted_as_such_and_a_new_site_is_the_template_s_size
# HR8 a policy file others can write is taken
hr '    if uid != 0 || !plain || mode & 0o022 != 0 {' \
   '    if uid != 0 || !plain || (false && mode & 0o022 != 0) {' \
   the_policy_is_off_only_when_its_file_is_absent
# HR9 the customer's plan names which line the host crossed
sc '        Some(HOST_FULL)' \
   '        crate::hostread::judged(&seen.host).and_then(Result::err).map(aib_cloud::hostcap::Stop::code)' \
   a_full_host_stops_the_plan_with_one_word_and_no_numbers
# HR10 the plan does not judge the host at all
sc '    } else if let Some(Err(_)) = crate::hostread::judged(&seen.host) {' \
   '    } else if let Some(Err(_)) = None::<Result<(), ()>> {' \
   a_full_host_stops_the_plan_with_one_word_and_no_numbers
# HR11 (3e53b hostread N2) a note file others can write is written to
hr $'        || m.mode() & 0o022 != 0\n        || m.len() > NOTE_MAX' \
   $'        || m.len() > NOTE_MAX' \
   the_note_is_not_written_where_it_could_be_bent
# HR12 (3e53b hostread N1) a policy file too long is read in part
hr '    if m.len() > 4096 {' \
   '    if false && m.len() > 4096 {' \
   a_dangling_link_is_no_absent_policy
# HR13 (f163c hostread L1) a new site is sized by any template, not the one it is cloned from
hr '        .find(|(id, _)| *id == aib_cloud::site::TEMPLATE_CT)?' \
   $'        .filter(|(_, g)| g.is_some_and(|g| g.template))\n        .last()?' \
   a_stuck_read_is_noted_as_such_and_a_new_site_is_the_template_s_size
# HR14 (f163c hostread L2) an unused volume on the pool is not counted
hr '            || numbered("unused")' \
   '            || (false && numbered("unused"))' \
   guests_count_at_their_worst_and_only_on_the_pool
