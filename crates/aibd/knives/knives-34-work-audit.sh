#!/usr/bin/env bash
# aib-knives: os=macos   # 90856 11-25 E3 r2: a test its knives expect red already fails on ubuntu unmutated (false bite there)
# aib-knives: timeout=120m
# what a work seat does, journaled; each seat commits as itself (a9136 11-19, W1 condition 6,
# 0eed7 VERIFY N2). Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
wa() { python3 -I scripts/knife.py crates/aibd/src/work_audit.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "work_audit::tests::$3"; }
# WA1 the after hash is the before hash
wa '        let after = sha12(p);' '        let after = o.before.clone(); // knife' \
   a_work_seats_file_change_and_command_are_each_one_record
# WA2 a failed command is recorded as passed
wa '               "command": scrub(command, home), "failed": told.failed, "secs": secs}),' \
   '               "command": scrub(command, home), "failed": false, "secs": secs}), // knife' \
   a_work_seats_file_change_and_command_are_each_one_record
# WA3 a read tool is recorded as a change
wa '    let key = FILE_TOOLS.iter().find(|(t, _)| *t == name)?.1;' \
   '    let key = FILE_TOOLS.iter().find(|(t, _)| *t == name).map_or("file_path", |x| x.1); // knife' \
   a_work_seats_file_change_and_command_are_each_one_record
# WA4 every work seat commits under one name
wa '    let who = format!("{name} ({short})");' '    let who = format!("trial ({short})"); let _ = name; // knife' \
   each_work_seat_commits_as_itself
# WA5 the home folder is written into a record
wa '        t = t.replace(h, "~");' '        t = t.replace(h, h); // knife' \
   a_record_says_no_home_folder_and_no_key_shape
# WA6 a key-like run is kept
wa '        if run.chars().count() >= SECRET_RUN {' '        if run.chars().count() >= usize::MAX { // knife' \
   a_record_says_no_home_folder_and_no_key_shape
# WB1 (afb95 2.1.5 r2 M1) a command asked to run in the background is taken as ended when it starts
wa '                let started = o.command.is_some() && !failed && (o.background || goes_on);' \
   '                let started = o.command.is_some() && !failed && (goes_on || (o.background && false)); // knife' \
   a_background_command_is_neither_green_nor_red_until_it_ends
# WB2 the result's own words (running in background, moved there when its time was up) are not read
wa '    text || line["tool_use_result"]["backgroundTaskId"].is_string()' \
   '    (text && false) || line["tool_use_result"]["backgroundTaskId"].is_string() // knife' \
   a_background_command_is_neither_green_nor_red_until_it_ends
# WB3 a background command's red end is recorded as green
wa '        ("completed" | "failed", Some(n)) if n != 0 => Ok(true),' \
   '        ("completed" | "failed", Some(n)) if n != 0 => Ok(false), // knife' \
   a_background_command_is_neither_green_nor_red_until_it_ends
# WB4 an end with no exit code is guessed
wa '        ("killed" | "stopped", _) => Err(STOPPED),' \
   '        ("killed" | "stopped", _) => Ok(true), // knife' \
   a_background_command_is_neither_green_nor_red_until_it_ends
# WB5 a background command's end is taken as an act of the seat's
wa '    payload["background"] != ENDED && payload["unheard"] != GONE' \
   '    payload["background"] != ENDED || payload["unheard"] != GONE // knife' \
   a_background_commands_end_is_no_act_of_the_seats
# WB6 (afb95 N1) one refused before it ran is taken as going on
wa '                let started = o.command.is_some() && !failed && (o.background || goes_on);' \
   '                let started = o.command.is_some() && (o.background || goes_on); // knife' \
   a_background_command_is_neither_green_nor_red_until_it_ends
# WB21 (aeb5c on fe76c4627 L2) a run of the tests claude did not let run is a red one
wa '            "tool_result" if b["is_error"] == true && begins_not_let(b) => Some(Seen::Denied {' \
   '            "tool_result" if b["is_error"] == 1 && begins_not_let(b) => Some(Seen::Denied { // knife' \
   a_test_run_claude_did_not_let_run_is_not_red
# WB22 the other way: a red run that prints those words did not run
wa '    let rest = said.strip_prefix(begins);' \
   '    let rest = said.find(begins).map(|at| &said[at + begins.len()..]); // knife' \
   a_test_run_claude_did_not_let_run_is_not_red
# WB7 (afb95 r3 M1) a result whose line was cut is dropped, as before
wa '            if this && o.command.is_some() {' '            if this && o.command.is_none() { // knife' \
   a_command_whose_result_line_was_cut_is_recorded_as_not_heard
# WB8 its call is closed with it: a result heard later is lost
wa '                o.told = true;' '                o.told = true; o.command = None; // knife' \
   a_command_whose_result_line_was_cut_is_recorded_as_not_heard
# WB9 what a session left open is dropped, as before
wa '    open.iter().filter_map(|o| not_heard(o, GONE)).collect()' \
   '    open.iter().filter_map(|o| not_heard(o, GONE)).take(0).collect() // knife' \
   a_command_left_open_by_a_session_is_recorded_as_not_heard
# WB10 (afb95 on dd2055918 L1) a test run's beginning is not recorded
wa '                if begun {' '                if begun && false { // knife' \
   a_test_run_is_recorded_when_it_begins_and_when_it_ends
# WB16 its end is an act too: a build is counted twice
wa '                        background: o.begun.then_some(ENDED),' \
   '                        background: o.going.then_some(ENDED), // knife' \
   a_test_run_is_recorded_when_it_begins_and_when_it_ends
# WB17 one not let run stays begun for good
wa '                if let Some(o) = o.filter(|o| o.begun) {' \
   '                if let Some(o) = o.filter(|o| o.begun && false) { // knife' \
   a_test_run_is_recorded_when_it_begins_and_when_it_ends
# WB18 (18992 on dd2055918 L1) what goes on now is not told
wa '        .filter(|o| o.seat == seat && !o.told)' \
   '        .filter(|o| o.seat == seat && o.told) // knife' \
   a_command_that_has_not_ended_is_told_as_going_on
# WB19 (做法 r3 §1) the command is read after it is masked: two masked alike are one
wa '    let same = key.map(|k| k.of(o.folder.as_deref(), &run.what));' \
   '    let same = key.map(|k| k.of(o.folder.as_deref(), &scrub(&run.what, None))); // knife' \
   a_record_says_what_its_command_is
# WB20 (afb95 r3 L1) a run of no test says nothing of it
wa '                none_ran: printed(b, aib_core::runs::none_ran),' \
   '                none_ran: printed(b, |t| aib_core::runs::none_ran(t) && t.is_empty()), // knife' \
   a_run_of_no_test_says_so
wk() { python3 -I scripts/knife.py crates/aibd/src/work_audit/key.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "work_audit::key::tests::$3"; }
# WK1 (afb95 r3 L5) a key that is there is put over
wk '    if !p.try_exists()? {' '    let _ = std::fs::remove_file(p); if !p.try_exists()? { // knife' \
   a_key_is_made_once_and_never_put_over_another
# WK2 the digest is made without the key: a short password is guessed back
wk '        h.update(self.bytes);' '        h.update([0u8; LEN]); // knife' \
   the_same_command_is_the_same_with_one_key_in_one_folder
# WB11 claude's PowerShell is not heard
wa '["Bash", "PowerShell", CODEX]' '["Bash", "Power", CODEX]' \
   a_powershell_command_is_one_record
# WB12 codex: no exit code is 0
wa '        (Some("completed"), Some(0)) => done(false, false),' \
   '        (Some("completed"), Some(0) | None) => done(false, false), // knife' \
   a_codex_command_says_how_it_ended
# WB13 codex: a command not let run is green
wa '        (Some("declined"), _) => Seen::Refused { id },' \
   '        (Some("declined"), _) => done(false, false), // knife' \
   a_codex_command_says_how_it_ended
# WB14 codex: what the person typed is the AI's
wa 'Some("userShell" | "unifiedExecInteraction"))' 'Some("unifiedExecInteraction"))' \
   a_codex_command_says_how_it_ended
# WB15 codex: an end said twice is two records
wa '                if closed().contains(&call) || open_calls().contains_key(&call) {' \
   '                if open_calls().contains_key(&call) { // knife' \
   a_codex_command_is_told_once_and_counts_without_its_start
wm() { python3 -I scripts/knife.py crates/aibd/src/work_audit/mask.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "work_audit::mask::tests::$3"; }
# WM1 (afb95 r3 L6) a password joined to its flag is kept
wm '                out.push_str("-p");' '                out.push_str(bare); // knife' \
   a_secret_on_a_command_line_is_masked_whole
# WM2 a command inside a quoted word is not read
wm '            quoted(&mut out, w, depth);' '            out.push_str(w); let _ = quoted; // knife' \
   a_secret_on_a_command_line_is_masked_whole
# WM3 every program's -p is a password: psql's port, cargo's package
wm '            p if PASS_P.contains(&p) => pass_p = true,' '            p if PASS_P.contains(&p) || !ssh => pass_p = true, // knife' \
   a_command_with_no_secret_is_left_as_it_is
# WM4 the login of an address is kept
wm "filter(|a| host[..*a].contains(':'))" "filter(|a| host[..*a].contains('!'))" \
   a_secret_on_a_command_line_is_masked_whole
# WM5 (18992, afb95 on dd2055918) only the first name=value of a word is looked at
wm "        if at < from || !names_one(&last_name(head).to_ascii_lowercase()) {" \
   "        if head.contains('=') || at < from || !names_one(&last_name(head).to_ascii_lowercase()) { // knife" \
   a_secret_on_a_command_line_is_masked_whole
# WM6 a secret in JSON is kept
wm '    masked(&json(text), 0)' '    masked(&{ let _ = json; text.to_owned() }, 0) // knife' \
   a_secret_on_a_command_line_is_masked_whole
# WG1 / WG2 a work seat's folder is a repository with one commit by the seat, made once
# (0eed7 VERIFY-mom-preview-entry r1)
# WM7 (afb95 on 26759c2bf L2) a login before a secret's name=value is kept
wm '        out.push_str(&no_login(&word[from..=at]));' '        out.push_str(&word[from..=at]); // knife' \
   a_secret_on_a_command_line_is_masked_whole
# WM8 curl's cookie joined to its flag is kept
wm '        if let Some(flag) = jar.filter(|f| curl &&' '        if let Some(flag) = jar.filter(|f| !curl &&' \
   a_secret_on_a_command_line_is_masked_whole
# WM9 (18992 N3) a quote kept by a backslash ends the secret
wm 'Some(v) if close == "\"" => (v, closes(v, close)),' 'Some(v) if close == "\"" => (v, v.find(close)),' \
   a_secret_on_a_command_line_is_masked_whole
wg() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seats::tests::$3"; }
wg '    git(&["init", "-q"])?;' '    // knife' \
   a_work_seats_folder_is_a_repository_with_one_commit_by_the_seat
wg '    if dir.join(".git").exists() {' '    if false { // knife' \
   a_work_seats_folder_is_a_repository_with_one_commit_by_the_seat
# WG3 the open no longer makes the folder a repository (the page's real entry, N-webonly-c4)
python3 -I scripts/knife.py crates/aibd/src/seats.rs \
   '        if let Ok(Err(e)) = tokio::task::spawn_blocking(move || init_work_repo(&dir, &env)).await {' \
   '        if let Ok(Err(e)) = tokio::task::spawn_blocking(move || { let _ = (&dir, &env); Ok::<bool, String>(false) }).await { // knife' \
   --expect-fail a_work_seat_opens_in_another_work_seats_own_folder_and_no_other \
   -- cargo test -p aibd --locked --test seats_page_open_dgrs a_work_seat_opens_in_another_work_seats_own_folder_and_no_other
# WH1 inside a preview the stand-in HOME is the home, so the real home's .claude refuses a
# with_seat work seat (0eed7 VERIFY-realentry-79c88372 H)
wg '    let preview = lookup("AIBD_PREVIEW").as_deref() == Some("1");' \
   '    let preview = lookup("AIBD_PREVIEW").as_deref() == Some("never"); // knife' \
   inside_a_preview_the_handed_real_home_is_the_home

# WT1 a .claude holding only claude's own .cc-writes refuses the work seat's folder (0eed7 VERIFY-realentry-f68d3048 M1); red on the first assert_eq (.cc-writes alone gives None)
python3 scripts/knife.py crates/aibd/src/seats.rs '        if !CLAUDE_OWN_TRAIL.iter().any(|t| name == *t) {' '        if !CLAUDE_OWN_TRAIL.iter().any(|t| name == *t) || true {' --expect-fail a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings \
  -- cargo test -p aibd --locked --lib seats::tests::a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings
# WT3 an empty .claude refuses the folder again (5b560 12-11; red on empty_folder_refused). One-line anchor (aeb5c 12-11: xtask knife-anchors reads no quote across lines)
python3 scripts/knife.py crates/aibd/src/seats.rs '    let Ok(entries) = std::fs::read_dir(&p) else {' '    if std::fs::read_dir(&p).is_ok_and(|mut d| d.next().is_none()) { return true; } let Ok(entries) = std::fs::read_dir(&p) else {' --expect-fail a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings \
  -- cargo test -p aibd --locked --lib seats::tests::a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings
# WT4 the lock of claude's timers refuses the folder (aeb5c 12-11 M1; red on timer_lock_refused)
python3 scripts/knife.py crates/aibd/src/seats.rs '[&str; 2] = [".cc-writes", "scheduled_tasks.lock"];' '[&str; 2] = [".cc-writes", ".cc-writes"];' --expect-fail a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings \
  -- cargo test -p aibd --locked --lib seats::tests::a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings
# WT5 the tasks themselves are taken as the trail (red on timer_tasks_taken)
python3 scripts/knife.py crates/aibd/src/seats.rs '[&str; 2] = [".cc-writes", "scheduled_tasks.lock"];' '[&str; 3] = [".cc-writes", "scheduled_tasks.lock", "scheduled_tasks.json"];' --expect-fail a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings \
  -- cargo test -p aibd --locked --lib seats::tests::a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings
# WT6 a .claude that is a link is followed (red on linked_folder_taken). One-line anchor (aeb5c 12-11)
python3 scripts/knife.py crates/aibd/src/seats.rs '    if meta.file_type().is_symlink() {' '    if meta.file_type().is_symlink() && false {' --expect-fail a_claude_folder_that_is_a_link_or_holds_one_refuses \
  -- cargo test -p aibd --locked --lib seats::tests::a_claude_folder_that_is_a_link_or_holds_one_refuses
# WT7 a link under one of the trail names is taken (red on linked_trail_taken)
python3 scripts/knife.py crates/aibd/src/seats.rs '        if !e.file_type().is_ok_and(|t| !t.is_symlink()) {' '        if !e.file_type().is_ok_and(|t| !t.is_symlink() || true) {' --expect-fail a_claude_folder_that_is_a_link_or_holds_one_refuses \
  -- cargo test -p aibd --locked --lib seats::tests::a_claude_folder_that_is_a_link_or_holds_one_refuses
# WT2 anything else in .claude is taken as the trail too; red on the assert_eq after settings.json is written next to .cc-writes
python3 scripts/knife.py crates/aibd/src/seats.rs '        if !CLAUDE_OWN_TRAIL.iter().any(|t| name == *t) {' '        if !CLAUDE_OWN_TRAIL.iter().any(|t| name == *t) && name.is_empty() {' --expect-fail a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings \
  -- cargo test -p aibd --locked --lib seats::tests::a_claude_folder_holding_only_claudes_own_trail_is_no_project_settings

# WF1 a third work seat is let into a shared folder (DECISION-workseat-3plus-a9136-1120 3)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '            Some((c, _)) if work_seats_in(&st, &c).await >= MAX_WORK_SEATS_PER_FOLDER => {' '            Some((c, _)) if work_seats_in(&st, &c).await > MAX_WORK_SEATS_PER_FOLDER => { // knife' --expect-fail a_work_seat_opens_in_another_work_seats_own_folder_and_no_other \
  -- cargo test -p aibd --locked --test seats_page_open_dgrs a_work_seat_opens_in_another_work_seats_own_folder_and_no_other
# WF2 own_tree is ignored: the third seat falls on the shared folder's cap
python3 -I scripts/knife.py crates/aibd/src/seats.rs '            Some((c, owner)) if req.own_tree => {' '            Some((c, owner)) if req.own_tree && c.is_empty() => { // knife' --expect-fail a_work_seat_with_its_own_tree_writes_beside_the_folder_not_in_it \
  -- cargo test -p aibd --locked --test seats_page_open_dgrs a_work_seat_with_its_own_tree_writes_beside_the_folder_not_in_it
# WP1 a work seat's PATH leaves the xcrun stub first (519d0 VERIFY-selftest L4)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    if !is_file(&bin.join("git")) {' '    if !is_file(&bin.join("git")) || bin.exists() || !bin.exists() { // knife' --expect-fail a_work_seats_git_skips_the_xcrun_stub_when_a_developer_git_is_there \
  -- cargo test -p aibd --locked --lib seats::tests::a_work_seats_git_skips_the_xcrun_stub_when_a_developer_git_is_there
# FO1 a seat sharing another seat's folder does not say whose it is
python3 -I scripts/knife.py crates/aibd/src/seats.rs '        return (name != me && is_seat(name))' '        return (name != me && is_seat(name) && false) // knife' --expect-fail a_seat_says_whose_folder_or_tree_it_works_in \
  -- cargo test -p aibd --locked --lib seats::tests::a_seat_says_whose_folder_or_tree_it_works_in
# FO2 a seat in its own tree off another seat's folder does not say whose
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    let owner = base_author(p, read)?;' '    let owner = base_author(p, read).filter(|_| false)?; // knife' --expect-fail a_seat_says_whose_folder_or_tree_it_works_in \
  -- cargo test -p aibd --locked --lib seats::tests::a_seat_says_whose_folder_or_tree_it_works_in
# SA1 the page's seat_archive is not taken
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs '        Some(ARCHIVE) => return seat_archive(st, page, body).await,' '        Some(ARCHIVE) if false => return seat_archive(st, page, body).await, // knife' --expect-fail the_page_archives_a_stopped_seat_and_not_a_running_one \
  -- cargo test -p aibd --locked --test seat_restart the_page_archives_a_stopped_seat_and_not_a_running_one
# WF3 a restart does not count the folder's writers (5d33a PREREAD-nx d523a5af L1)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs '    if crate::seats::restart_overfills(&st, seat_id).await {' '    if crate::seats::restart_overfills(&st, seat_id).await && false { // knife' --expect-fail restarting_a_seat_into_a_full_folder_is_refused \
  -- cargo test -p aibd --locked --test seats_page_open_dgrs restarting_a_seat_into_a_full_folder_is_refused
# TS1 a tree's state counts nothing not merged
python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs '    let present = git(' '    let present = true || git( // knife' --expect-fail a_seats_copy_is_its_own_clone_and_says_what_is_not_merged \
  -- cargo test -p aibd --locked --lib seat_worktree::tests::a_seats_copy_is_its_own_clone_and_says_what_is_not_merged
# TS2 the seat list leaves out a tree seat's state
python3 -I scripts/knife.py crates/aibd/src/seats.rs '        if v["folder_owner"]["how"] != "tree" {' '        if v["folder_owner"]["how"] != "tree" || v.is_object() { // knife' --expect-fail a_work_seat_with_its_own_tree_writes_beside_the_folder_not_in_it \
  -- cargo test -p aibd --locked --test seats_page_open_dgrs a_work_seat_with_its_own_tree_writes_beside_the_folder_not_in_it
# MB1 a conflict is not taken back (the author's folder is left half-merged)
python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs '        if git(&base_dir, hooks, &["merge", "--abort"]).is_err() {' '        if (&base_dir, hooks).1.exists() && false { // knife' --expect-fail a_seats_copy_merges_back_and_a_conflict_leaves_the_base_as_it_was \
  -- cargo test -p aibd --locked --lib seat_worktree::tests::a_seats_copy_merges_back_and_a_conflict_leaves_the_base_as_it_was
# MB2 a base with changes not committed is merged into
python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs '    if merging(&base_dir) || tracked_changed(&base_dir, hooks)? {' '    if merging(&base_dir) || tracked_changed(&base_dir, hooks)? && false { // knife' --expect-fail a_seats_copy_merges_back_and_a_conflict_leaves_the_base_as_it_was \
  -- cargo test -p aibd --locked --lib seat_worktree::tests::a_seats_copy_merges_back_and_a_conflict_leaves_the_base_as_it_was
# MB3 an open, idle seat is refused again (519d0 11-21: only a seat in a turn is)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    if expect.is_none() && st.sessions.in_turn(&seat_id) {' '    if expect.is_none() && !st.sessions.in_turn(&seat_id) {' --expect-fail a_work_seat_with_its_own_tree_writes_beside_the_folder_not_in_it \
  -- cargo test -p aibd --locked --test seats_page_open_dgrs a_work_seat_with_its_own_tree_writes_beside_the_folder_not_in_it
# QS1 a seat waiting for a slot does not say so
python3 -I scripts/knife.py crates/aibd/src/sessions.rs '            .filter_map(|(i, q)| q.rec.seat_id.clone().map(|s| (s, i + 1)))' '            .filter_map(|(i, q)| q.rec.seat_id.clone().map(|s| (s, i + 1)).filter(|_| false))' --expect-fail a_seat_waiting_for_a_slot_says_its_place_and_the_limit \
  -- cargo test -p aibd --locked --test seat_restart a_seat_waiting_for_a_slot_says_its_place_and_the_limit
# MC1 a merge-back conflict is no decide card
python3 -I scripts/knife.py crates/aibd/src/slots.rs '        "seat.merge_conflict" => Some(1),' '        "seat.merge_conflict" => Some(6), // knife' --expect-fail a_merge_back_conflict_is_a_decide_card_naming_its_files \
  -- cargo test -p aibd --locked --lib slots::tests::a_merge_back_conflict_is_a_decide_card_naming_its_files
# AB1 a merge back goes into an author seat in a turn (both asks share author_in_turn: since
# a39613359 the second ask alone also refused, so the first one broken survived; PR #1023 k065)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    !author.is_empty() && sessions.in_turn(author)' '    !author.is_empty() && sessions.in_turn(author) && false // knife' --expect-fail a_work_seat_with_its_own_tree_writes_beside_the_folder_not_in_it \
  -- cargo test -p aibd --locked --test seats_page_open_dgrs a_work_seat_with_its_own_tree_writes_beside_the_folder_not_in_it
# VM1 /version does not say how many sessions run at once
python3 -I scripts/knife.py crates/aibd/src/workspace.rs '    body["max_sessions"] = json!(st.sessions.max_running());' '    body["max_sessions"] = json!(st.sessions.max_running() * 0 + 99); // knife' --expect-fail a_seat_waiting_for_a_slot_says_its_place_and_the_limit \
  -- cargo test -p aibd --locked --test seat_restart a_seat_waiting_for_a_slot_says_its_place_and_the_limit
# CL1 removed (b4297, 5d33a PREREAD-fileurl L2): the copy comes over a file:// URL, where git
# ignores --local and never hard-links, so the knife cannot bite; knives-27 FU2 guards the URL
# CL2 a copy's head is read through a branch name with .. (the read refuses it too: aeb5c on
# a3dbec446 M2)
python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs '        if part.is_empty() || part == "." || part == ".." {' '        if part.is_empty() || part == "." { // knife' --expect-fail a_copys_head_is_read_without_git_and_a_bad_branch_name_is_not \
  -- cargo test -p aibd --locked --lib seat_worktree::tests::a_copys_head_is_read_without_git_and_a_bad_branch_name_is_not
# BU1 an author's repo naming a program in its config is merged into (5d33a REVIEW-gitinseatrepo M1)
python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs '    if let Err(why) = repo_safe(&base_dir) {' '    if let Err(why) = repo_safe(&base_dir).and(Err::<(), String>(String::new())).or(Ok::<(), String>(())) { // knife' --expect-fail an_authors_repo_naming_a_program_in_its_config_is_not_merged_into \
  -- cargo test -p aibd --locked --lib seat_worktree::tests::an_authors_repo_naming_a_program_in_its_config_is_not_merged_into
# BU4 the seat list fetches into the author's repo
python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs '    let unmerged = if present {' '    let _ = take_head(tree, hooks); let unmerged = if present { // knife' --expect-fail a_seats_copy_is_its_own_clone_and_says_what_is_not_merged \
  -- cargo test -p aibd --locked --lib seat_worktree::tests::a_seats_copy_is_its_own_clone_and_says_what_is_not_merged
# MU1 a refused 合回 for its settings is no 壞了 card
python3 -I scripts/knife.py crates/aibd/src/slots.rs '        "seat.merge_unsafe" => Some(2),' '        "seat.merge_unsafe" => Some(6), // knife' --expect-fail a_merge_back_conflict_is_a_decide_card_naming_its_files \
  -- cargo test -p aibd --locked --lib slots::tests::a_merge_back_conflict_is_a_decide_card_naming_its_files
