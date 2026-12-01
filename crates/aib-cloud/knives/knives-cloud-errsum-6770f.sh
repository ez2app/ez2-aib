#!/usr/bin/env bash
# aib-knives: os=any
# F4a site errors summary and F6a backup last (6770f 11-30, DECISION-council-ez2scope; 3e53b
# SPEC-site-errors-mask E0-E5). Each knife takes one rule away and must turn its own test red
# on the assertion (reason: leak_* / e*_row), not on a build error. Run from the repo root.
set -eu
ek() { python3 -I scripts/knife.py crates/aib-cloud/src/errsum.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-cloud --locked --lib "$3"; }
bk() { python3 -I scripts/knife.py crates/aib-cloud/src/backup.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-cloud --locked --lib "$3"; }
hk() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aib-cloud-host --locked "$4"; }
# ES1 a slug holding a host word, CT number or site code is sent (E5)
ek '        !w.is_empty() && slug.contains(w.as_str())' \
   '        !w.is_empty() && slug.contains(w.as_str()) && w.is_empty() // knife' \
   e5_a_slug_made_of_the_host_s_name_or_ct_number_is_sent_empty
# ES2 the summary sends the slug without checking it (E5)
ek '        let slug = if slug_ok(raw, &self.forbidden) {' \
   '        let slug = if !raw.is_empty() || slug_ok(raw, &self.forbidden) { // knife' \
   e5_a_slug_made_of_the_host_s_name_or_ct_number_is_sent_empty
# ES3 an all-digit slug (a CT number) passes the shape check
ek '    if !shape || b.iter().all(u8::is_ascii_digit) {' \
   '    if !shape || (b.iter().all(u8::is_ascii_digit) && !shape) { // knife' \
   every_rendered_row_passes_the_gate_s_check_and_fits_eighty
# ES4 a slug longer than fits the 80-character line is sent
ek '        && b.len() <= SLUG_MAX' \
   '        && b.len() <= SLUG_MAX * 4 // knife' \
   a_slug_is_only_its_folder_name
# ES5 lines older than a day, or ahead of now, are counted
ek '        if at > self.now.saturating_add(AHEAD_SECS) || at + WINDOW_SECS < self.now {' \
   '        if at > self.now.saturating_add(AHEAD_SECS * 100) || at + WINDOW_SECS * 2 < self.now { // knife' \
   only_the_last_day_is_counted_and_lines_without_a_time_are_set_aside
# (no knife on line_ok's `line.len() <= 80`: its other checks already hold a line to 79
#  characters at most — kind 7, source 6, slug 40, count 6, time 10 — so it guards nothing a
#  test can reach; the MISS on 11-30 showed it)
# BL1 a newer day folder that could not be listed is skipped, and an older day is shown
bk '                    return (ct, Last::Unknown);' \
   '                    continue; // knife' \
   the_last_dump_of_each_ct_is_its_newest_usable_one
# BL2 a CT not found in the folders looked at is "none" although not all were looked at
bk '            (ct, if complete { Last::None } else { Last::Unknown })' \
   '            (ct, if complete || !complete { Last::None } else { Last::Unknown }) // knife' \
   the_last_dump_of_each_ct_is_its_newest_usable_one
# BL3 a dump too small to be one counts as the last backup
bk '                    .any(|o| kind(&o.name) == Kind::Dump(ct) && o.size >= DUMP_MIN_BYTES)' \
   '                    .any(|o| kind(&o.name) == Kind::Dump(ct) && o.size >= DUMP_MIN_BYTES / 1024) // knife' \
   the_last_dump_of_each_ct_is_its_newest_usable_one
# HE1 one CT not known still writes the others' days (the gate would believe them)
hk backupcmd.rs '            backup::Last::Unknown => return "unknown\n".to_owned(),' \
   '            backup::Last::Unknown => "unknown", // knife' \
   the_last_file_names_every_ct_once_or_says_unknown_whole
# HE2 an unreadable site record is skipped, and its words are not kept out of slugs
hk errorscmd.rs '        let rec: Value = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;' \
   '        let Some(rec) = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue }; // knife' \
   a_records_folder_that_cannot_be_read_gives_no_words_at_all
# FA1 a version with letters or words in it (a plugin's filter, a PHP error) reaches the card
fk() { python3 -I scripts/knife.py crates/aib-cloud/src/facts.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-cloud --locked --lib "$3"; }
fk '            .all(|p| !p.is_empty() && p.len() <= 4 && p.bytes().all(|c| c.is_ascii_digit()));' \
   '            .all(|p| !p.is_empty() && p.len() <= 400); // knife' \
   only_a_plain_version_is_written
# FA2 a site record that cannot be read is skipped, and the file names fewer sites than there are
hk factscmd.rs '        let rec: Value = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;' \
   '        let Some(rec) = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue }; // knife' \
   records_that_cannot_all_be_read_give_no_list
# SW1 the state file is written into a folder others may write to (3e53b M1)
hk backupcmd.rs '        && meta.mode() & 0o022 == 0' \
   '        && meta.mode() & 0o022 == meta.mode() & 0o022 // knife' \
   the_state_file_is_written_only_into_a_folder_its_owner_alone_writes
# SW2 the state file is written into a folder of someone else's
hk backupcmd.rs '        && meta.uid() == want_uid' \
   '        && (meta.uid() == want_uid || want_uid != u32::MAX) // knife (still reads want_uid: -D warnings)' \
   the_state_file_is_written_only_into_a_folder_its_owner_alone_writes
# SW3 a link planted where the new file goes is followed (root writes through it)
hk backupcmd.rs '        .create_new(true)' \
   '        .create(true).truncate(true) // knife' \
   the_state_file_is_written_only_into_a_folder_its_owner_alone_writes
# SW4 the mode is left to open() and the umask: a root timer under umask 077 writes 0600
hk backupcmd.rs '        .set_permissions(fs::Permissions::from_mode(0o644))' \
   '        .set_permissions(fs::Permissions::from_mode(fs::metadata(&tmp)?.permissions().mode())) // knife (keeps what open() and the umask left)' \
   the_state_file_is_readable_by_the_gate_whatever_the_umask
