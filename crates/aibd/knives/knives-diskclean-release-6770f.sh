#!/usr/bin/env bash
# RL1–RL12, RL15, N1, FI2 (6770f; DESIGN-diskclean-release-leftovers-ebab8-1128 r1; 3e53b
# PRE-READ-diskclean-release-3e53b-1128 M1–M3, L1–L2, N1): AIB's own release leftovers are
# listed only when nothing says keep them — what runs, this aibd, what the service entry starts
# (by identity), the newest build that can roll back (signed like the running one, read and
# never run), a preview on its list or with anything running in it, a staged build under an
# update or within its hour, the newest by name and by time. Each, broken, turns its own test red
# and still builds under -D warnings. RL13 / RL14 (Downloads) wait for the release file names
# (ebab8 11-28 10:25). Run from the repo root.
# aib-knives: os=unix   # the identity tests use hard links and inodes (cfg(unix))
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs "$1" "$2" --expect-fail "disk_clean::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean::tests::$3"; }
# RL1 this aibd under another name (a hard link) is listed
k '        out.extend(ident_at(e).ok()?.map(|i| (i, "running")));' '        out.extend(ident_at(e).ok()?.filter(|_| false).map(|i| (i, "running"))); // knife' what_runs_or_the_service_starts_is_never_listed
# RL4 a build another process runs (a preview's aibd) is listed
k '        out.extend(ident_at(p).ok()?.map(|i| (i, "running")));' '        out.extend(ident_at(p).ok()?.filter(|_| false).map(|i| (i, "running"))); // knife' what_runs_or_the_service_starts_is_never_listed
# RL2 what the service entry starts is listed
k '        out.extend(ident_at(s).ok()?.map(|i| (i, "service")));' '        out.extend(ident_at(s).ok()?.filter(|_| false).map(|i| (i, "service"))); // knife' what_runs_or_the_service_starts_is_never_listed
# RL3 a service entry, once there, takes the place of what runs
k '    for s in &roots.service {' '    out.retain(|_| roots.service.is_empty()); for s in &roots.service { // knife' what_runs_or_the_service_starts_is_never_listed
# RL5 processes that cannot be read are taken as none
k '    let Some(procs) = procs else {' '    let Some(procs) = procs.or(Some(&[][..])) else { // knife' unread_processes_list_no_kept_build
# RL6 a build that cannot roll back counts as the one kept
k '                        let (_, v) = mine.iter().find(|(q, _)| q == p)?;' '                        let (_, v) = mine.iter().find(|(q, _)| q == p).or(mine.first())?; // knife' the_kept_build_is_one_that_can_roll_back
# RL7 none here can roll back, and every one is listed
k '                if items.is_empty() {' '                if items.is_empty() && false { // knife' the_kept_build_is_one_that_can_roll_back
# RL8 a program is started from this module
k '        if cs.verify(&p, &requirement).is_err() {' '        let _ = std::process::Command::new(&p); if cs.verify(&p, &requirement).is_err() { // knife' a_kept_build_is_checked_and_read_never_run
# RL8b a build is taken as able to roll back without its signature
k '        if cs.verify(&p, &requirement).is_err() {' '        if cs.verify(&p, &requirement).is_err() && false { // knife' a_kept_build_is_checked_and_read_never_run
# RL9 a preview something runs in is listed
k $'            .or_else(|| in_use(procs, &p).then_some("in_use"))\n            .or_else(|| match rel {' $'            .or_else(|| (in_use(procs, &p) && false).then_some("in_use"))\n            .or_else(|| match rel {' a_preview_is_listed_only_off_the_list_and_idle
# RL9b a preview on the list is listed
k '                    .filter(|(_, n, _)| live.iter().any(|l| l == n))' '                    .filter(|(_, n, _)| live.iter().any(|l| l == n) && false) // knife' a_preview_is_listed_only_off_the_list_and_idle
# RL9c the list's retired mark is read the other way
k '            .filter(|r| r.get("retired").and_then(Value::as_bool) != Some(true))' '            .filter(|r| r.get("retired").and_then(Value::as_bool) != Some(false)) // knife' a_preview_is_listed_only_off_the_list_and_idle
# RL11 a staged build is listed under an update
k '        Rel::Staged if roots.update_running => {' '        Rel::Staged if roots.update_running && false => { // knife' a_staged_build_waits_for_the_update_and_its_hour
# RL11b a staged build is listed within its hour
k '                Some(t) if now_secs.saturating_sub(t) >= age => None,' '                Some(t) if now_secs.saturating_sub(t) >= age || t > 0 => None, // knife' a_staged_build_waits_for_the_update_and_its_hour
# RL12 the newest by time is not kept (a name that sorts later wins alone)
k '    let by_time = items.iter().filter(|i| i.2.is_some()).max_by_key(|i| i.2);' '    let by_time = items.iter().filter(|i| i.2.is_some() && false).max_by_key(|i| i.2); // knife' the_newest_by_name_and_by_time_are_both_kept
# RL12b the newest by name is not kept
k '        .max_by(|a, b| digits(&a.1).cmp(&digits(&b.1)).then_with(|| a.1.cmp(&b.1)));' '        .max_by(|a, b| digits(&a.1).cmp(&digits(&b.1)).then_with(|| a.1.cmp(&b.1))).filter(|_| false); // knife' the_newest_by_name_and_by_time_are_both_kept
# rule 5 a pairing log is old after an hour, not a day
k '        Rel::PreviewLog => 86_400,' '        Rel::PreviewLog => RECENT_SECS, // knife' a_previews_old_pairing_logs_are_listed
# RL15 the move takes the processes of the scan, not of the move
k '        let (cands, skips) = scan_rule(rule, roots, procs, now);' '        let (cands, skips) = scan_rule(rule, roots, procs.map(|_| &[][..]), now); // knife' a_build_that_runs_by_the_move_is_not_moved
# N1 any `aibd.<x>` is taken for a kept build (aibd.sqlite among them)
k '        .and_then(|r| r.strip_prefix(".bak-").or_else(|| r.strip_prefix(".prev-")))' '        .and_then(|r| r.strip_prefix(".").or_else(|| r.strip_prefix(".prev-"))) // knife' only_the_three_shapes_of_a_kept_build_are_ours
# FI2 (DESIGN-fileid-6770f-1128, 3e53b PRE-READ-fileid L1 3) a running program whose identity cannot be read is skipped as if it were not there
k '        out.extend(ident_at(p).ok()?.map(|i| (i, "running")));' '        out.extend(ident_at(p).ok().flatten().map(|i| (i, "running"))); // knife' a_kept_program_whose_identity_cannot_be_read_lists_nothing
echo "diskclean release knives: 20/20 bite"
