#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SP (001c4 12-08; afb95 REVIEW-pr944-site-push-security-c2f0b-1208 M3, REVIEW-site-push-worker-r0 /
# REVIEW-site-push-undo-b09d7b011c): the host's side of a stage push and its undo. The gate refuses a
# site without root's stage marker, a plan that asks a signature, another card's or a past package,
# a package over the cap, the 21st push in an hour; root's worker never touches a guard-yes site, runs
# every container step as the site's user with both environments emptied (runuser / env -i, curl -q,
# wp in its safe form), puts the old folder back when the package does not land as sent, caps the
# old folder it keeps, refuses a keep file longer than it writes (M1) and keeps only the folders an
# undo or a person can still use, with room on its own file system first (M2). Each knife must turn
# its own test red.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }

# ---- the gate: plans and the stage (site_push_plan.rs, site_push_stage.rs)
# SP1 a push planned for a site without root's stage marker (a live site)
k site_push_plan.rs $'    let Some(guard) = stage_marker(facts.marker) else {\n        return Err("push_live_refused");\n    };\n    if let Some(t) = facts.ledger {' \
  $'    let guard = stage_marker(facts.marker).unwrap_or(false);\n    if let Some(t) = facts.ledger {' \
  site_push_plan::tests::a_push_is_planned_only_for_an_own_stage_site_and_this_cards_put
# SP2 stage-push-apply takes a plan that asks the owner's signature
k site_push_plan.rs '    if p.get("sign") != Some("none") || !matches!(p.action.as_str(), "push" | "push-undo") {' \
  '    if !matches!(p.action.as_str(), "push" | "push-undo") {' \
  site_push_plan::tests::a_stage_push_is_refused_without_marker_card_time_or_hour
# SP3 stage-push-apply on a site whose stage marker went away (read as the plan's guard yes: only the
# marker check can refuse it)
k site_push_plan.rs '    let guard = stage_marker((facts.marker)(&p.target).as_deref()).ok_or("push_live_refused")?;' \
  '    let guard = stage_marker((facts.marker)(&p.target).as_deref()).unwrap_or(true);' \
  site_push_plan::tests::a_stage_push_is_refused_without_marker_card_time_or_hour
# SP4 the 21st push of a site in one hour
k site_push_plan.rs '    if kept.len() >= PUSHES_PER_HOUR {' \
  '    if kept.len() > PUSHES_PER_HOUR {' \
  site_push_plan::tests::a_stage_site_takes_twenty_pushes_an_hour
# SP5 another card's package (same tenant, other serial)
k site_push_stage.rs '    (now < s.expires_at && len == s.size && s.serial == who.serial).then_some(s)' \
  '    (now < s.expires_at && len == s.size).then_some(s)' \
  site_push_stage::tests::another_tenants_put_id_and_a_past_one_are_not_staged
# SP6 a package past its hour
k site_push_stage.rs '    (now < s.expires_at && len == s.size && s.serial == who.serial).then_some(s)' \
  '    ((now < s.expires_at || true) && len == s.size && s.serial == who.serial).then_some(s)' \
  site_push_stage::tests::another_tenants_put_id_and_a_past_one_are_not_staged
# SP7 a package over the cap is taken
k site_push_stage.rs '    if size > MAX_PKG {' \
  '    if size > MAX_PKG + 1 {' \
  site_push_stage::tests::size_and_hash_words_outside_their_shape_are_refused

# ---- root's worker: checks (site_push_run.rs)
# SP8 the staged bytes are not hashed again
k site_push_run.rs '    if sha_hex(&bytes) != sha {' \
  '    if sha_hex(&bytes) != sha && false {' \
  site_push_run::tests::check_refuses
# SP9 the worker takes a site without the stage marker
k site_push_run.rs $'    .ok_or("push_live_refused")?;\n    if p.get("guard")' \
  $'    .unwrap_or(false);\n    if p.get("guard")' \
  site_push_run::tests::check_refuses
# SP10 a plan that asks a signature runs unsigned
k site_push_run.rs '    if !matches!(p.action.as_str(), "push" | "push-undo") || p.get("sign") != Some("none") {' \
  '    if !matches!(p.action.as_str(), "push" | "push-undo") {' \
  site_push_run::tests::check_refuses
# SP11 guard yes passes the worker's check (afb95 M2 of the worker review)
k site_push_run.rs $'    if guard {\n        return Err("push_guard_not_ready");' \
  $'    if guard && false {\n        return Err("push_guard_not_ready");' \
  site_push_run::tests::w7_guard_yes_is_refused_before_the_site_is_touched
# SP12 push() itself writes onto a guard-yes site
k site_push_run.rs $'    if job.guard {\n        return Done::Failed("push_guard_not_ready");\n    }\n    let Some(dir) = site_dir(state, &job.code) else {\n        return Done::Failed("unavailable");\n    };\n    // one push' \
  $'    if job.guard && false {\n        return Done::Failed("push_guard_not_ready");\n    }\n    let Some(dir) = site_dir(state, &job.code) else {\n        return Done::Failed("unavailable");\n    };\n    // one push' \
  site_push_run::tests::w7_guard_yes_is_refused_before_the_site_is_touched

# ---- root's worker: the push (site_push_run.rs)
# SP13 a package that does not land as sent is kept (W11)
k site_push_run.rs '    let landed = wrote && landed(host, job, pkg);' \
  '    let landed = wrote && (landed(host, job, pkg) || true);' \
  site_push_run::tests::w11_a_package_that_does_not_land_as_sent_is_put_back
# SP14 a broken site after the push is kept (W5)
k site_push_run.rs 'matches!(host.health(job), Ok(Health::Ok));' \
  '(matches!(host.health(job), Ok(Health::Ok)) || true);' \
  site_push_run::tests::w5_a_push_that_breaks_the_site_is_put_back
# SP15 a put-back that does not read back is called restored (W6)
k site_push_run.rs '            Ok(Some(out)) => sums(&out, &job.slug).ok() == old,' \
  '            Ok(Some(out)) => sums(&out, &job.slug).ok() == old || true,' \
  site_push_run::tests::w6_a_put_back_that_does_not_read_back_needs_a_person
# SP16 the old folder's cap (W10)
k site_push_run.rs '        if self.n.saturating_add(b.len() as u64) > OLD_MAX {' \
  '        if self.n.saturating_add(b.len() as u64) > OLD_MAX + 1 {' \
  site_push_run::tests::w10_an_old_folder_over_the_limit_stops_before_a_write_and_leaves_no_file
# SP17 a broken site is pushed onto (W8)
k site_push_run.rs '        Ok(Health::Broken) => return Done::Failed("push_site_broken"),' \
  '        Ok(Health::Broken) => {}' \
  site_push_run::tests::w8_a_broken_site_or_a_full_disk_is_not_touched
# SP18 no room on the host for root's copy (afb95 M2: statvfs)
k site_push_run.rs '        Ok(b) if b >= ROOT_ROOM => {}' \
  '        Ok(b) if b >= ROOT_ROOM - 1 => {}' \
  site_push_run::tests::w12_no_room_on_the_host_for_root_s_copy_stops_before_a_write
# SP19 a keep file longer than root writes read in part (afb95 M1, over the cap)
k site_push_run.rs '    (b.len() as u64 <= OLD_MAX).then_some(b)' \
  '    (b.len() as u64 <= OLD_MAX + 1).then_some(b)' \
  site_push_run::tests::u7_a_keep_file_longer_than_root_writes_is_refused_not_cut
# SP20 a keep file at the cap refused (afb95 M1, the other way)
k site_push_run.rs '    (b.len() as u64 <= OLD_MAX).then_some(b)' \
  '    (b.len() as u64 <= OLD_MAX - 1).then_some(b)' \
  site_push_run::tests::u7_a_keep_file_longer_than_root_writes_is_refused_not_cut
# SP21 an older push's keep folder stays (afb95 M2)
k site_push_run.rs $'        prune(&dir);\n        return Done::Succeeded(result(job, push_id, &counts, "ok"));' \
  '        return Done::Succeeded(result(job, push_id, &counts, "ok"));' \
  site_push_run::tests::u8_root_keeps_only_the_folders_an_undo_or_a_person_can_use
# SP22 a needs_recovery push's keep folder goes (afb95 M2, the other way)
k site_push_run.rs '                && (r.state == "needs_recovery" || (r.state == "applied" && Some(id) == last))' \
  '                && (r.state == "needs_recovery" && false || (r.state == "applied" && Some(id) == last))' \
  site_push_run::tests::u8_root_keeps_only_the_folders_an_undo_or_a_person_can_use

# ---- root's worker: the undo (site_push_run.rs)
# SP23 an undo of a push that is not the last
k site_push_run.rs '    let row = match plan::undoable(&rows, &u.push_id) {' \
  '    let row = match rows.iter().find(|r| r.push_id == u.push_id).ok_or("push_id_unknown") {' \
  site_push_run::tests::u3_only_the_last_standing_push_is_taken_back
# SP24 an undo that does not read back is called undone
k site_push_run.rs '                Ok(now) if Some(&now) == old.as_ref() => Back::Same,' \
  '                Ok(now) if Some(&now) == old.as_ref() || true => Back::Same,' \
  site_push_run::tests::u4_an_undo_that_does_not_read_back_needs_a_person
# SP25 an undo goes on without what the push kept
k site_push_run.rs '        (Some(s), None) => {' \
  '        (Some(s), _) => {' \
  site_push_run::tests::u5_what_the_push_kept_is_needed_before_anything_is_touched
# SP26 files the plugin wrote said as a plain restore failure (afb95 N2)
k site_push_run.rs '            "push_undo_extra_files"' \
  '            "push_restore_failed"' \
  site_push_run::tests::u9_files_the_plugin_wrote_after_the_push_are_said_and_a_refused_reload_is_not_a_failure

# ---- the host's argv (site_push_host.rs)
# SP27 a step runs as root, not the site's user (H1, W4)
k site_push_host.rs $'        "-u",\n        &job.site,\n        "--",\n        "env",\n        "-i",\n        SITE_PATH,\n        "LC_ALL=C",\n        "HOME=/nonexistent",\n    ]);\n    v.extend' \
  $'        "-u",\n        "root",\n        "--",\n        "env",\n        "-i",\n        SITE_PATH,\n        "LC_ALL=C",\n        "HOME=/nonexistent",\n    ]);\n    v.extend' \
  site_push_host::tests::w4_every_step_runs_as_the_site_user_with_both_environments_emptied
# SP28 tar keeps the package's owners (W4)
k site_push_host.rs $'            "-x",\n            "--no-same-owner",' \
  $'            "-x",\n            "--same-owner",' \
  site_push_host::tests::w4_every_step_runs_as_the_site_user_with_both_environments_emptied
# SP29 curl reads a .curlrc (H5 / N3)
k site_push_host.rs $'        "curl",\n        "-q",' \
  $'        "curl",\n        "-s",' \
  site_push_host::tests::n3_curl_reads_no_curlrc_and_is_bounded
# SP30 wp reads a config file (W9)
k site_push_host.rs $'        "HOME=/nonexistent",\n        "WP_CLI_CONFIG_PATH=/dev/null",' \
  $'        "HOME=/nonexistent",\n        "WP_CLI_CONFIG_PATH=/etc/wp-cli.yml",' \
  site_push_host::tests::w9_wp_runs_in_the_safe_form
# SP31 wp loads its packages (W9)
k site_push_host.rs $'        WP_CLI,\n        "--skip-packages",' \
  $'        WP_CLI,\n        "--skip-plugins",' \
  site_push_host::tests::w9_wp_runs_in_the_safe_form

# ---- every step bounded (5b560 / aeb5c M3: time, output, environment, the reviewed limits)
# SP32 a step's time not bounded
k site_push_host.rs '    crate::probe::run_bytes_input(&mut command(argv), Duration::from_secs(secs), max, input)' \
  '    crate::probe::run_bytes_input(&mut command(argv), Duration::from_secs(secs + 60), max, input)' \
  site_push_host::tests::host_steps_are_bounded_in_time_and_output
# SP33 a step's first part taken as all of its output
k site_push_host.rs '        (_, true) => Err(()),' \
  '        (b, true) => Ok(b),' \
  site_push_host::tests::host_steps_are_bounded_in_time_and_output
# SP34 the host's environment reaches a step
k site_push_host.rs '        .env_clear()' \
  '        .env_remove("AIB_KNIFE_NONE")' \
  site_push_host::tests::host_steps_are_bounded_in_time_and_output
# SP35 a step limit raised past the reviewed one
k site_push_host.rs 'const TAR_SECS: u64 = 300;' \
  'const TAR_SECS: u64 = 3000;' \
  site_push_host::tests::host_steps_are_bounded_in_time_and_output
# SP36 a reload not measured taken as done
k site_push_host.rs $'            eprintln!("site push: reload not measured yet (A8)");\n            Err(())' \
  $'            eprintln!("site push: reload not measured yet (A8)");\n            Ok(None)' \
  site_push_host::tests::the_reload_is_the_a8_readback_s_service

# ---- a site a person must look at takes no more push or undo (afb95 M4; gate and root)
# SP37 site-plan push on such a site
k site_push_plan.rs '        if needs_recovery(&ledger_rows(t).ok_or("push_ops_closed")?) {' \
  '        if needs_recovery(&ledger_rows(t).ok_or("push_ops_closed")?) && false {' \
  site_push_plan::tests::a_site_needing_a_person_takes_no_more_push_or_undo
# SP38 site-plan push-undo on such a site
k site_push_plan.rs '    if needs_recovery(&rows) {' \
  '    if needs_recovery(&rows) && false {' \
  site_push_plan::tests::a_site_needing_a_person_takes_no_more_push_or_undo
# SP39 stage-push-apply on such a site
k site_push_plan.rs '        if needs_recovery(&ledger_rows(&t).ok_or("push_ops_closed")?) {' \
  '        if needs_recovery(&ledger_rows(&t).ok_or("push_ops_closed")?) && false {' \
  site_push_plan::tests::a_site_needing_a_person_takes_no_more_push_or_undo
# SP40 root's push on such a site
k site_push_run.rs '        Some(rows) if plan::needs_recovery(&rows) => return Done::Failed("push_needs_recovery"),' \
  '        Some(rows) if plan::needs_recovery(&rows) && false => return Done::Failed("push_needs_recovery"),' \
  site_push_run::tests::u8_root_keeps_only_the_folders_an_undo_or_a_person_can_use
# SP41 root's undo on such a site
k site_push_run.rs '    if plan::needs_recovery(&rows) {' \
  '    if plan::needs_recovery(&rows) && false {' \
  site_push_run::tests::u10_an_older_push_needing_a_person_stops_the_undo_of_the_last

# ---- the reload and the health check, their values filled from the A8 readback (5b560 12-08 (c))
# SP42 any service name taken
k site_push_host.rs '    if matches!(s, "apache2" | "lsws") {' \
  '    if matches!(s, "apache2" | "lsws") || !s.is_empty() {' \
  site_push_host::tests::a_reload_runs_only_a_listed_service_in_the_site_s_container
# SP43 the reload runs a name the list refused
k site_push_host.rs '        Reload::Service(s) if service_ok(s) => {' \
  '        Reload::Service(s) if service_ok(s) || !s.is_empty() => {' \
  site_push_host::tests::a_reload_runs_only_a_listed_service_in_the_site_s_container
# SP44 a PHP version part of three digits taken
k site_push_host.rs '        p.is_some_and(|p| (1..=2).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))' \
  '        p.is_some_and(|p| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))' \
  site_push_host::tests::a_reload_runs_only_a_listed_service_in_the_site_s_container
# SP45 the service name not ended from systemctl's options
k site_push_host.rs $'                "reload",\n                "--",\n                s,' \
  $'                "reload",\n                s,' \
  site_push_host::tests::a_reload_runs_only_a_listed_service_in_the_site_s_container
# SP46 the home page asked of a name, not of the container's own loopback (A8: http on port 80 only)
k site_push_host.rs '        "http://127.0.0.1/",' \
  '        "http://localhost/",' \
  site_push_host::tests::the_home_page_is_asked_of_the_container_itself_over_http
# SP47 the site's own name not sent with the ask (nginx would answer its default server)
k site_push_host.rs '        &format!("Host: {}", job.domain),' \
  '        &format!("Host: {}", job.code),' \
  site_push_host::tests::the_home_page_is_asked_of_the_container_itself_over_http

# ---- aeb5c X1: the site's own user and folder are its site code (the table's 4th word), as
# `site create` made them; the container code stays root's ledger folder and stage marker
# SP48 the worker names the site by the container code
k site_push_run.rs '        site: row.site.clone(),' \
  '        site: row.code.clone(),' \
  site_push_run::tests::check_finds_the_job_and_the_package
# SP49 every container step runs as a user named by the container code
k site_push_host.rs $'        &job.site,\n        "--",\n        "env",\n        "-i",\n        SITE_PATH,\n        "LC_ALL=C",\n        "HOME=/nonexistent",\n    ]);' \
  $'        &job.code,\n        "--",\n        "env",\n        "-i",\n        SITE_PATH,\n        "LC_ALL=C",\n        "HOME=/nonexistent",\n    ]);' \
  site_push_host::tests::w4_every_step_runs_as_the_site_user_with_both_environments_emptied
# SP50 the package lands in a folder named by the container code
k site_push_host.rs '    format!("/var/www/{}/wp-content/{}s", job.site, job.kind)' \
  '    format!("/var/www/{}/wp-content/{}s", job.code, job.kind)' \
  site_push_host::tests::w4_every_step_runs_as_the_site_user_with_both_environments_emptied
# SP51 the room check reads a folder named by the container code
k site_push_host.rs '    as_site(job, &["df", "-Pk", &format!("/var/www/{}", job.site)])' \
  '    as_site(job, &["df", "-Pk", &format!("/var/www/{}", job.code)])' \
  site_push_host::tests::w4_every_step_runs_as_the_site_user_with_both_environments_emptied
# SP52 wp is pointed at a folder named by the container code
k site_push_host.rs '    let path = format!("--path=/var/www/{}", job.site);' \
  '    let path = format!("--path=/var/www/{}", job.code);' \
  site_push_host::tests::w9_wp_runs_in_the_safe_form
# SP53 a reload other than the A8 readback's (5b560 12-08: php8.5-fpm, the conservative choice)
k site_push_host.rs 'pub const RELOAD: Reload = Reload::Service("php8.5-fpm");' \
  'pub const RELOAD: Reload = Reload::NotNeeded;' \
  site_push_host::tests::the_reload_is_the_a8_readback_s_service
# SP54 wp's is-active check runs as a user named by the container code (aeb5c X1 N1)
k site_push_host.rs $'        "-u",\n        &job.site,\n        "--",\n        "env",\n        "-i",\n        SITE_PATH,\n        "LC_ALL=C",\n        "HOME=/nonexistent",\n        "WP_CLI_CONFIG_PATH=/dev/null",' \
  $'        "-u",\n        &job.code,\n        "--",\n        "env",\n        "-i",\n        SITE_PATH,\n        "LC_ALL=C",\n        "HOME=/nonexistent",\n        "WP_CLI_CONFIG_PATH=/dev/null",' \
  site_push_host::tests::w9_wp_runs_in_the_safe_form
