#!/usr/bin/env bash
# aib-knives: os=unix   # the clean plan / run test is cfg(unix) (a link and the version folders)
# DRK1–DRK43 less DRK42 (DESIGN-preview-dryrun-ebab8-1128 r1; 3e53b PRE-READ-preview-dryrun-3e53b-1128 M1–M3,
# DR2–DR10 DR13–DR15): a preview run dry raises no window, takes and counts no gate, never runs a dry
# ticket (not even once the switch is off), only reads a real one; an act with no plan, a batch, a
# key and a pairing are refused; the switch is a preview's own, for its own id, two hours; what an act
# says it would do is what its run does; the log keeps a hash and a cut list.
# Each, broken, turns its own test red.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ow() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "owner_ok::dry_tests::$3" \
  -- cargo test -p aibd --locked --lib "owner_ok::dry_tests::$3"; }
dr() { python3 -I scripts/knife.py crates/aibd/src/dryrun.rs "$1" "$2" --expect-fail "dryrun::tests::$3" \
  -- cargo test -p aibd --locked --lib "dryrun::tests::$3"; }
dc() { python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs "$1" "$2" --expect-fail "disk_clean::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean::tests::$3"; }
pf() { python3 -I scripts/knife.py crates/aibd/src/perf_page.rs "$1" "$2" --expect-fail "perf_page::tests::$3" \
  -- cargo test -p aibd --locked --lib "perf_page::tests::$3"; }
rd() { python3 -I scripts/knife.py crates/aibd/src/disk_clean_red.rs "$1" "$2" --expect-fail "disk_clean_red::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean_red::tests::$3"; }
sx() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "dryrun::tests::$3" \
  -- cargo test -p aibd --locked --lib "dryrun::tests::$3"; }
gd() { python3 -I scripts/knife.py crates/aibd/src/guide.rs "$1" "$2" --expect-fail "dryrun::tests::$3" \
  -- cargo test -p aibd --locked --lib "dryrun::tests::$3"; }
wsk() { python3 -I scripts/knife.py crates/aibd/src/workspace.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test dryrun_reads "$3"; }
dok() { python3 -I scripts/knife.py crates/aibd/src/docs.rs "$1" "$2" --expect-fail "dryrun::tests::$3" \
  -- cargo test -p aibd --locked --lib "dryrun::tests::$3"; }
trk() { python3 -I scripts/knife.py crates/aibd/src/tree_read.rs "$1" "$2" --expect-fail "dryrun::tests::$3" \
  -- cargo test -p aibd --locked --lib "dryrun::tests::$3"; }
puk() { python3 -I scripts/knife.py crates/aibd/src/preview_up.rs "$1" "$2" --expect-fail "preview_up::tests::$3" \
  -- cargo test -p aibd --locked --lib "preview_up::tests::$3"; }
pvk() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" --expect-fail "preview::tests::$3" \
  -- cargo test -p aibd --locked --lib "preview::tests::$3"; }
# DRK1 (M1, DR2) a dry ticket's record matches like a real one
ow '        && !rec.dry' '        && true // knife' a_dry_record_never_matches
# DRK2 (M1, DR3) a real ticket sent while dry is used up and runs
ow '        let take_while_dry = (self.dry)();' '        let take_while_dry = false; // knife' a_real_ticket_sent_while_dry_is_only_read
# DRK3 (M2, DR5) a real ask while dry raises the window
ow '        let ask_while_dry = (self.dry)();' '        let ask_while_dry = false; // knife' while_dry_nothing_else_is_asked
# DRK4 (M2, DR5) an act with no plan gets a dry ticket (a guessed would)
ow '        if !(self.dry)() || !crate::dryrun::PLANNED.contains(&ask.operation) {' '        if !(self.dry)() { // knife' while_dry_nothing_else_is_asked
# DRK5 (M3, DR6) a batch is asked while dry
ow '        let batch_while_dry = (self.dry)();' '        let batch_while_dry = false; // knife' while_dry_nothing_else_is_asked
# DRK6 (M1) a dry ticket is read as dry once the switch is off
ow '        (self.dry)()' '        true // knife' a_dry_ticket_raises_nothing_and_never_runs
# DRK7 (DR14) the switch is read outside a preview
dr '    if !preview {' '    if !preview && false { // knife' the_switch_is_on_only_in_its_own_preview_for_two_hours
# DRK8 (DR15, N1) another preview id's switch is read
dr '    (Some(id) == my_id && at <= now && now < until).then_some(until)' '    let _ = (id, my_id); (at <= now && now < until).then_some(until) // knife' the_switch_is_on_only_in_its_own_preview_for_two_hours
# DRK9 (DR13, L1) the switch stays on past two hours
dr 'pub const ON_SECS: u64 = 2 * 3_600;' 'pub const ON_SECS: u64 = 1_000_000; // knife' the_switch_is_on_only_in_its_own_preview_for_two_hours
# DRK10 (DR5) an act that cannot run dry answers 403, not 501
dr '    let status = if unsupported {' '    let status = if false { // knife' a_dry_answer_is_marked_and_unsupported_is_501
# DRK11 (L2) the log keeps the whole would
dr '                            Value::Array(a.iter().take(LOG_WOULD_MAX).cloned().collect())' '                            Value::Array(a.to_vec()) // knife' the_log_keeps_the_hash_and_a_cut_would
# DRK12 (M3, DR7) a key is taken while dry
dr 'pub const REFUSED_KINDS: &[&str] = &[crate::owner_batch::KIND, crate::account_relay::ADD];' 'pub const REFUSED_KINDS: &[&str] = &[crate::owner_batch::KIND]; // knife' trust_acts_never_run_dry
# DRK13 (M3, DR6) a pairing is confirmed again while dry
dr 'pub const REFUSED_ROUTES: &[&str] = &[crate::guard::PAIR_CONFIRM, crate::guard::PAIR_RECONFIRM];' 'pub const REFUSED_ROUTES: &[&str] = &[crate::guard::PAIR_CONFIRM]; // knife' trust_acts_never_run_dry
# DRK14 (L3) the switch is turned on by any caller
dr '    if !matches!(c, crate::guard::Caller::StartupToken) {' '    if !matches!(c, crate::guard::Caller::StartupToken) && false { // knife' only_the_terminal_turns_it_on_from_the_parent
# DRK15 (M2, DR8) the clean would names a skipped id as moved
dc '            Planned::Skip { id, reason } => skips.push(json!({"id": id, "reason": reason})),' '            Planned::Skip { id, reason } => { moves.push(json!({"id": id})); skips.push(json!({"reason": reason})) } // knife' the_plan_writes_nothing_and_the_run_moves_what_it_said
# DRK16 (M2, DR8) emptying deletes a name that is not a trash item of the plan
dc "        if item_at(name).is_none() || name.contains(['/', '\\\\']) {" '        if false { // knife' emptying_runs_the_plan_it_showed
# DRK17 (M2, DR8) the perf would is not the run's list
pf '        .map(|p| json!({"id": p.id, "seat": p.seat}))' '        .filter(|_| false).map(|p| json!({"id": p.id, "seat": p.seat})) // knife' the_dry_plan_is_what_the_run_lowers
# DRK18 (3e53b REVIEW N1) a switch left from before stays at a preview's start
dr '        let _ = std::fs::remove_file(p);' '        let _ = p; // knife' a_left_switch_is_gone_at_start
# DRK19 (N4) a JSON answer past the cap is read whole and turns into a 500
dr '    if body.size_hint().lower() > MARK_MAX as u64 {' '    if body.size_hint().lower() > u64::MAX - 1 { // knife' a_long_answer_goes_on_unmarked
# DRK20 (N2, DR7) adding a key is not refused while dry
dr '    dry && kind.is_some_and(|k| REFUSED_KINDS.contains(&k))' '    dry && kind.is_some_and(|k| k == crate::owner_batch::KIND) // knife' a_key_added_while_dry_never_reaches_the_act
# DRK21 (N3) a dry ticket for this very list reads as held for another
ow '                    && v.rec.params_sha256 != params_sha256(&ask.params)' '                    && !v.rec.params_sha256.is_empty() // knife' a_dry_ticket_for_another_list_is_held_not_this_ones
# DRK22 (N3) dry, another list answers not_approved, not the real run's trash_changed
dc '        if let Err(why) = empty_answer(dry_this_list, || crate::owner_ok::dry_held(&ticket, &ask)) {' '        if let Err(why) = empty_answer(dry_this_list, || false) { // knife' a_dry_empty_answers_the_real_reason
# DRK23 (3e53b PRE-READ-pvtry-rejoin M1) the dry check is only for asks without typing (as if left in Owner::ask): a red delete asked while dry raises its windows
ow '        let ask_while_dry = (self.dry)();' '        let ask_while_dry = typed.is_none() && (self.dry)(); // knife' a_red_delete_asked_while_dry_raises_nothing
# DRK24 (M1) a place that puts a ticket in the table does not read the switch first
ow '        let child_while_dry = (self.dry)();' '        let child_while_dry = false; // knife' every_window_and_ticket_is_behind_the_dry_switch
# DRK25 (M2) a batch approved for real before the switch is taken while dry
ow '        let list_while_dry = (self.dry)();' '        let list_while_dry = false; // knife' a_real_batch_is_not_used_while_dry
# DRK26 (M2) an item of a real batch gets its ticket while dry
ow '        let child_while_dry = (self.dry)();' '        let child_while_dry = false; // knife' a_real_batch_is_not_used_while_dry
# DRK27 (M3) the red delete moves without the owner's yes (a ticket sent while dry would run)
rd '    if !crate::owner_ok::approved_for(&ticket, &ask) {' '    if !crate::owner_ok::approved_for(&ticket, &ask) && false { // knife' a_red_delete_moves_nothing_before_the_owners_yes
# DRK28 (3e53b PRE-READ-pvtry-rejoin L1) an act not listed runs dry
dr '    dry && !kind.is_some_and(|k| RUNS_DRY.contains(&k))' '    dry && !kind.is_some_and(|k| RUNS_DRY.contains(&k)) && false // knife' while_dry_only_the_listed_acts_run
# DRK29 (L1) a write (a read mark) is listed as running dry
dr '    crate::perf_page::PLAN,' '    crate::perf_page::PLAN, crate::messages::READ, // knife' while_dry_only_the_listed_acts_run
# DRK30 (L1) a route that is not a read runs dry
dr '    !route.is_some_and(|r| DRY_WRITE_ROUTES.contains(&r))' '    let _ = route; false // knife' while_dry_no_route_but_reads_and_acts_runs
# DRK31 (L1) a seat's acts run dry
sx '            if crate::dryrun::on() {' '            if crate::dryrun::on() && false { // knife' while_dry_only_the_listed_acts_run
# DRK32 (L1) a dry scan deletes old trash
dc '    if scan_while_dry {' '    if scan_while_dry && false { // knife' a_scan_deletes_no_trash_while_dry
# DRK33 (L1) the patrol writes while dry
dc '                if patrol_due(&home, now) && !crate::dryrun::on() {' '                if patrol_due(&home, now) { // knife' a_scan_deletes_no_trash_while_dry
# DRK34 (3e53b REVIEW-pvtry59 L2) a GET route not judged a read runs dry
dr '        return route.is_some_and(|r| !GET_READS.contains(&r) && !GET_DRY_SKIPS.contains(&r));' '        return route.is_some_and(|r| !GET_READS.contains(&r) && !GET_DRY_SKIPS.contains(&r)) && false; // knife' while_dry_no_route_but_reads_and_acts_runs
# DRK35 (L2) a GET that is a write (pair_code mints a credential) is listed as a read
dr '    crate::guard::GUIDE,' '    crate::guard::GUIDE, crate::guard::PAIR_CODE, // knife' while_dry_no_route_but_reads_and_acts_runs
# DRK36 (L2) the guide journals while dry (under version / guide)
gd '    if guide_while_dry {' '    if guide_while_dry && false { // knife' every_get_route_is_judged
# DRK37 (ebab8 23:20 (a), 3e53b C2) a dry tree read runs the outside-write check (lets go, removes the marker, journals)
wsk '        if let Some(p) = tree_path().filter(|_| !tree_while_dry) {' '        if let Some(p) = tree_path().filter(|_| !tree_while_dry || true) { // knife' while_dry_the_page_reads_the_tree_hosts_and_previews_and_nothing_is_written
# DRK38 (a) a dry preview-tree read makes its scratch folders
puk '    if !dirs_while_dry {' '    if !dirs_while_dry || true { // knife' heads_merge_into_the_previews_own_worktree
# DRK40 (a) a dry previews read reaps an ended build (and journals it)
pvk '    if ended.is_some() && reap_while_dry {' '    if ended.is_some() && reap_while_dry && false { // knife' a_dry_read_of_the_previews_reaps_nothing
# DRK43 (3e53b C1) the (a) reads are refused while dry (the page's tree / hosts / previews go dark)
dr '        return route.is_some_and(|r| !GET_READS.contains(&r) && !GET_DRY_SKIPS.contains(&r));' '        return route.is_some_and(|r| !GET_READS.contains(&r)); // knife' while_dry_no_route_but_reads_and_acts_runs
# DRK39 (a) a dry doc read writes its read event
dok '    let ev = ev.filter(|_| !doc_while_dry);' '    let ev = ev.filter(|_| !doc_while_dry || true); // knife' while_dry_a_read_skips_its_side_write
# DRK41 (a) a dry seat tree read writes its read event
trk '    if journal_while_dry {' '    if journal_while_dry && false { // knife' while_dry_a_read_skips_its_side_write
# DRK42 retired with 49a132cbe8's hosts cache-only gate (ebab8 23:29: hosts reads as cb11)
echo "KNIVES-OK dryrun 42"
