#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# BL1-BL13 (6770f 12-02, ebab8 15:50 / 16:22; c2f0b / f163c backup-why reads): `backup last` names rclone's config on the
# command line (the env file's absolute RCLONE_CONFIG, else root's) so it does not depend on the caller's HOME; reads
# backup.env the way bash sources it (an inline comment is no part of the value: 12-02 RCLONE_BIND); a failed listing
# writes its first and last line to the journal, masked, then cut with the last kept whole. Each knife must turn its test red.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# BL1 the env file's RCLONE_CONFIG not followed
k backupcmd.rs '        rclone_config(env),' \
  '        { let _ = rclone_config; ROOT_RCLONE_CONF }, // knife' \
  backupcmd::tests::rclone_is_told_its_config_and_never_hangs_on_home
# BL2 a relative or spaced RCLONE_CONFIG taken
k backupcmd.rs ".filter(|v| v.starts_with('/') && !v.contains(char::is_whitespace))" \
  '.filter(|v| !v.is_empty()) // knife' \
  backupcmd::tests::rclone_is_told_its_config_and_never_hangs_on_home
# BL3 an IPv4 address left in the journal line
k backupcmd.rs '    if parts.len() == 4' \
  '    if parts.len() == 5 // knife' \
  backupcmd::tests::a_failed_listing_says_why_masked
# BL4 a long key or account id left in the journal line
k backupcmd.rs '.map(|p| if p.chars().count() >= 20 { "#" } else { p })' \
  '.map(|p| if p.chars().count() >= 200 { "#" } else { p }) // knife' \
  backupcmd::tests::a_failed_listing_says_why_masked
# BL5 no cap on the journal line
k backupcmd.rs '    let last: String = last.chars().take(200).collect();' \
  '    let last: String = last.chars().take(2000).collect(); // knife' \
  backupcmd::tests::a_failed_listing_says_why_masked
# BL6 only the first line (rclone's cause is its last; c2f0b L1)
k backupcmd.rs '        .filter(|l| mask_line(l) != first)' \
  '        .filter(|_| false) // knife' \
  backupcmd::tests::a_failed_listing_says_why_masked
# BL7 an IPv6 address left in the journal line (c2f0b L2)
k backupcmd.rs '        if v6 {' \
  '        if v6 && word.is_empty() { // knife' \
  backupcmd::tests::a_failed_listing_says_why_masked
# BL8 no note when the listing failed (c2f0b L3)
k backupcmd.rs '                "backup: listing {remote} failed: {}",' \
  '                "backup: listing failed: {}", // knife' \
  backupcmd::tests::a_listing_that_could_not_be_had_leaves_a_note
# BL9 no note when rclone's answer is not its JSON
k backupcmd.rs "                Some(format!(\"backup: listing {remote}: not rclone's JSON\"))," \
  '                None, // knife' \
  backupcmd::tests::a_listing_that_could_not_be_had_leaves_a_note
# BL10 the last line cut instead of the first (c2f0b L on e0526bb631)
k backupcmd.rs '    let room = 200usize.saturating_sub(last.chars().count() + 3);' \
  '    let room = 200usize.saturating_sub(3); // knife' \
  backupcmd::tests::a_failed_listing_says_why_masked
# BL11 cut before masked: half a key shown
k backupcmd.rs '    let first = mask_line(lines.next().unwrap_or(""));' \
  '    let first = mask_line(&lines.next().unwrap_or("").chars().take(200).collect::<String>()); // knife' \
  backupcmd::tests::a_failed_listing_says_why_masked
# BL12 the inline comment kept in the value (the 12-02 RCLONE_BIND)
k backupcmd.rs "        .find(|(at, ch)| ch.is_whitespace() && value[*at..].trim_start().starts_with('#'))" \
  "        .find(|(at, ch)| ch.is_whitespace() && value[*at..].trim_start().starts_with('Z')) // knife" \
  backupcmd::tests::inline_env_comments_do_not_become_rclone_values
# BL13 trimmed in front, unlike bash (X= v taken as v)
k backupcmd.rs '    let value = value.trim_end();' \
  '    let value = value.trim(); // knife' \
  backupcmd::tests::inline_env_comments_do_not_become_rclone_values
