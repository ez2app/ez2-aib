#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# NF1-NF22 (18992 12-12, DESIGN-site-info-final-18992 and its r2): what a site's container says of itself becomes a
# number, a version or a fixed word, or nothing. Each knife, put in, must turn its test red, for the reason named in
# its line. Run from the repo root.
set -eo pipefail
set -eu
si() { python3 -I scripts/knife.py crates/aib-cloud/src/siteinfo.rs "$1" "$2" --expect-fail "siteinfo::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "siteinfo::tests::$3"; }
# NF1 no limit seen is said as the plan's (red on cpu_max_is_unread)
si '    let milli = seen??;' \
   '    let milli = seen?.or(limit_x100.map(|x| u64::from(x) * 10))?; // knife' \
   a_number_past_the_site_s_own_is_not_said
# NF2 a limit past the record's is said (red on cpu_past_record)
si '    (milli > 0 && milli <= ruler).then_some(milli)' \
   '    (milli > 0 && (milli <= ruler || true)).then_some(milli) // knife' \
   a_number_past_the_site_s_own_is_not_said
# NF3 the machine's memory is said (red on mem_past_record)
si '    if total > u64::from(memory_mb?) * 1024 * 1024 {' \
   '    if total > u64::from(memory_mb?) * 1024 * 1024 && false { // knife' \
   a_number_past_the_site_s_own_is_not_said
# NF4 a record without its memory is no ruler (red on mem_no_record)
si '    if total > u64::from(memory_mb?) * 1024 * 1024 {' \
   '    if memory_mb.is_some_and(|m| total > u64::from(m) * 1024 * 1024) { // knife' \
   a_number_past_the_site_s_own_is_not_said
# NF5 a disk far past its own size is taken (red on disk_window 101)
si '    if total > size || u128::from(total) * 100 < u128::from(size) * 90 {' \
   '    if u128::from(total) * 100 < u128::from(size) * 90 { // knife' \
   a_disk_is_taken_only_at_its_own_size
# NF6 a disk far below its own size is taken (red on disk_window 89)
si '    if total > size || u128::from(total) * 100 < u128::from(size) * 90 {' \
   '    if total > size || u128::from(total) * 100 < u128::from(size) * 80 { // knife' \
   a_disk_is_taken_only_at_its_own_size
# NF7 a disk of exactly 90% is not taken (red on disk_window 90)
si '    if total > size || u128::from(total) * 100 < u128::from(size) * 90 {' \
   '    if total > size || u128::from(total) * 100 <= u128::from(size) * 90 { // knife' \
   a_disk_is_taken_only_at_its_own_size
# NF8 a record naming another size is passed over (red on disk_record_differs)
si '    if record_gb.is_some_and(|r| r != size_gb) {' \
   '    if record_gb.is_some_and(|r| r == 0) { // knife' \
   a_disk_is_taken_only_at_its_own_size
# NF9 the size of the disk is said for what was measured (red on disk_measured)
si '    Used::new(total, total.checked_sub(block?.checked_mul(free?)?)?)' \
   '    Used::new(size, total.checked_sub(block?.checked_mul(free?)?)?) // knife' \
   a_disk_is_taken_only_at_its_own_size
# NF10 an address is a version (red on version_address)
si '        (ok && !address_like(text)).then(|| Version(text.to_owned()))' \
   '        (ok && (true || !address_like(text))).then(|| Version(text.to_owned())) // knife' \
   an_address_is_no_version_in_any_field
# NF11 an address is a plugin's version (red on plugin_version_shape)
si '    numbers_ok && tail_ok && !address_like(numbers)' \
   '    numbers_ok && tail_ok // knife' \
   an_address_is_no_version_in_any_field
# NF12 any tail is a plugin's version, a kernel's too (red on plugin_version_shape)
si '    let tail_ok = v.len() == end' \
   '    let tail_ok = true || v.len() == end // knife' \
   an_address_is_no_version_in_any_field
# NF13 a host word is looked for as the whole name only (red on plugin_left_out_not_said)
si '    hide.words().iter().any(|w| low.contains(w.as_str()))' \
   '    hide.words().iter().any(|w| low == w.as_str()) // knife' \
   a_plugin_named_by_the_host_is_left_out_and_said_to_be
# NF14 a plugin left out is not said to be (red on plugin_left_out_not_said)
si '            _ => out.complete = false,' \
   '            _ => out.complete = !out.items.is_empty(), // knife' \
   a_plugin_named_by_the_host_is_left_out_and_said_to_be
# NF15 a version with a host word is said (red on plugin_version_hidden)
si '        version.filter(|v| plugin_version_ok(v) && !hide.is_some_and(|h| names_the_host(v, h)));' \
   '        version.filter(|v| plugin_version_ok(v)); // knife' \
   a_plugin_named_by_the_host_is_left_out_and_said_to_be
# NF16 past 200 plugins nothing is cut (red on plugins_201)
si '            Some(p) if out.items.len() < PLUGINS_MAX => out.items.push(p),' \
   '            Some(p) if out.items.len() <= PLUGINS_MAX => out.items.push(p), // knife' \
   a_plugin_named_by_the_host_is_left_out_and_said_to_be
# NF17 any name is a plugin's (red on plugin_left_out_not_said)
si '    if !slug_ok(slug) || hide.is_some_and(|h| names_the_host(slug, h)) {' \
   '    if (!slug_ok(slug) && false) || hide.is_some_and(|h| names_the_host(slug, h)) { // knife' \
   a_plugin_named_by_the_host_is_left_out_and_said_to_be
# NF18 an answer of another version is read (red on info_version)
si '        if v["v"].as_u64() != Some(V) {' \
   '        if v["v"].as_u64() < Some(V) { // knife' \
   a_whole_answer_has_the_agreed_fields_only_and_reads_back
# NF19 a field not read is empty, not unread (red on info_unread)
si '        let num = |n: Option<u64>| n.map_or(json!(UNREAD), |n| json!(n));' \
   '        let num = |n: Option<u64>| n.map_or(json!(""), |n| json!(n)); // knife' \
   nothing_read_is_unread_in_every_field
# NF20 the plan alone counts as something read (red on info_empty_plan)
si '        *self == plan_only' \
   '        *self == plan_only && self.cpu_plan.is_none() // knife' \
   nothing_read_is_unread_in_every_field
# NF21 what stands below a good line is taken with it (red on host_below)
si '    Version::new(text.trim_end_matches('\''\n'\''), 2)' \
   '    Version::new(text.lines().next()?, 2) // knife' \
   what_a_host_prints_is_in_no_field
# NF22 more free memory than there is comes out as none used (red on mem_avail_past)
si '    Used::new(total, total.checked_sub(available)?)' \
   '    Used::new(total, total.saturating_sub(available)) // knife' \
   a_number_past_the_site_s_own_is_not_said
