#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# HI1-HI19 (18992 12-12, DESIGN-site-info-final-18992 and its r2): `entry site <code> info` reads the site's own
# container only, as the site's own user, word by word; the record and the container's own disk are rulers and fill
# nothing in; a site opened from now on names its disk in its record. Each knife, put in, must turn its test red,
# for the reason named in its line. Run from the repo root.
set -eo pipefail
set -eu
t() { python3 -I scripts/knife.py "crates/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked "$4"; }
hi() { t aib-cloud-host/src/siteinfocmd.rs "$1" "$2" "siteinfocmd::tests::$3"; }
pr() { t aib-cloud-host/src/probe.rs "$1" "$2" "siteinfocmd::tests::$3"; }
ce() { t aib-cloud-host/src/cardentry.rs "$1" "$2" "cardentry::tests::$3"; }
el() { t aib-cloud/src/entryline.rs "$1" "$2" "cardcall::tests::$3"; }
cr() { t aib-cloud-host/src/siteinfocmd.rs "$1" "$2" "sitecreatecmd::tests::$3"; }
lv() { t aib-cloud-host/src/siteinfocmd.rs "$1" "$2" "sitelive::tests::$3"; }
# HI1 a cell is read as the container's root (red on info_not_as_the_site)
hi '    ["pct", "exec", &ct, "--", "sudo", "-u", &spec.code, "--"]' \
   '    ["pct", "exec", &ct, "--", "sudo", "-u", ["root", &spec.code][0], "--"] // knife' \
   the_container_is_read_as_the_site_s_user_word_by_word
# HI2 the plugin list asks for updates, which writes (red on info_update_check)
hi '        "--skip-update-check",' \
   '        "--no-color", // knife' \
   the_container_is_read_as_the_site_s_user_word_by_word
# HI3 nginx is read where it says nothing (red on info_stderr)
hi '    let nginx = ask(&["nginx", "-v"], Says::Error, SMALL);' \
   '    let nginx = ask(&["nginx", "-v"], Says::Output, SMALL); // knife' \
   the_container_is_read_as_the_site_s_user_word_by_word
# HI4 a plugin list that failed is asked again without the flag (red on info_second_way)
hi '        let text = ask(&plugins_words(&path), Says::Output, LIST)?;' \
   '        let text = ask(&plugins_words(&path), Says::Output, LIST).or_else(|| ask(&["wp", &path, "plugin", "list", "--format=json"], Says::Output, LIST))?; // knife' \
   a_cell_that_does_not_read_is_unread_and_not_asked_another_way
# HI5 the record's memory stands in for what was not read (red on info_cell_unread)
hi '        memory: si::memory(total, free, rule.memory_mb),' \
   '        memory: si::memory(total.or(rule.memory_mb.map(|m| u64::from(m) << 20)), free.or(Some(1)), rule.memory_mb), // knife' \
   a_cell_that_does_not_read_is_unread_and_not_asked_another_way
# HI6 a record without a limit gets the default one (red on info_default_ruler)
hi '        memory_mb: num(&rec["limits"]["memory_mb"]),' \
   '        memory_mb: num(&rec["limits"]["memory_mb"]).or(Some(1024)), // knife' \
   the_record_and_the_own_disk_are_rulers_and_fill_nothing
# HI7 a record without its CPU gets the default plan (red on info_default_plan)
hi '        cpulimit_x100: num(&rec["limits"]["cpulimit_x100"]),' \
   '        cpulimit_x100: num(&rec["limits"]["cpulimit_x100"]).or(Some(200)), // knife' \
   the_record_and_the_own_disk_are_rulers_and_fill_nothing
# HI8 another container's disk is the ruler (red on info_other_disk)
hi '    let own = all.next().is_none() && site::rootfs_is_own(value, ct);' \
   '    let own = all.next().is_none() && (site::rootfs_is_own(value, ct) || true); // knife' \
   the_record_and_the_own_disk_are_rulers_and_fill_nothing
# HI9 a record's disk that is no number is passed over (red on info_disk_record)
hi '            v => Some(num(v).unwrap_or(0)),' \
   '            v => num(v), // knife' \
   the_record_and_the_own_disk_are_rulers_and_fill_nothing
# HI10 a quarantined site is gone into (red on info_quarantined)
hi '    if !(at.may_enter)(spec.ct) {' \
   '    if !(at.may_enter)(spec.ct) && false { // knife' \
   a_site_not_gone_into_is_asked_nothing_and_one_is_read_once_at_a_time
# HI11 two read one site at once (red on info_twice_at_once)
hi '            Err(std::fs::TryLockError::WouldBlock) => Ok(None),' \
   '            Err(std::fs::TryLockError::WouldBlock) => Ok(Some(Turn { _file: file })), // knife' \
   a_site_not_gone_into_is_asked_nothing_and_one_is_read_once_at_a_time
# HI12 plugins are listed though the words to hide do not read (red on info_no_words)
hi '    let hide = hide.filter(|_| spec.wp);' \
   '    let none = HostHide::new(&[], "", 0); let hide = hide.or(Some(&none)).filter(|_| spec.wp); // knife' \
   a_site_not_gone_into_is_asked_nothing_and_one_is_read_once_at_a_time
# HI13 a cell cut short is taken (red on info_cut_taken)
hi '        (!cut).then_some(text)' \
   '        (!cut || true).then_some(text) // knife' \
   a_cell_is_cut_by_its_time_and_by_the_time_of_all
# HI14 a cell is begun after the time of all (red on info_past_the_time)
hi '        if time.is_zero() {' \
   '        let time = time.max(Duration::from_secs(1)); if time.is_zero() { // knife' \
   a_cell_is_cut_by_its_time_and_by_the_time_of_all
# HI15 standard error is read from the other output (red on info_which_output)
pr '        Says::Error => (Stdio::null(), Stdio::piped()),' \
   '        Says::Error => (Stdio::null(), Stdio::null()), // knife' \
   a_cell_is_cut_by_its_time_and_by_the_time_of_all
# HI16 `info` needs another right than the status (red on info_right)
ce '            Ask::Info => ("entry-info", Request::Status),' \
   '            Ask::Info => ("entry-info", Request::CacheFlush), // knife' \
   the_words_and_nothing_else
# HI17 aibd's line is not the host's word (red on info_line_not_read)
el '        EntryAsk::Info => format!("entry site {c} info"),' \
   '        EntryAsk::Info => format!("entry site {c} site-info"), // knife' \
   every_line_aibd_writes_reads_as_what_it_asks
# HI18 an opening does not name its disk (red on opening_disk)
cr '        opening[DISK] = serde_json::json!(gb);' \
   '        let _ = (gb, opening); // knife' \
   an_opening_is_carried_on_through_limits_firewall_and_start
# HI19 the new site's record does not (red on site_disk)
lv '        record[DISK] = serde_json::json!(gb);' \
   '        let _ = (gb, record); // knife' \
   the_customer_of_the_opening_owns_the_site
