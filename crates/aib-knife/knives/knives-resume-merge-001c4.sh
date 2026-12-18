#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knife resume (agy's ledger, merged by 001c4 12-16 on 9ad07's plan): a BIT stands only on the
# whole tree it bit on (M1: a page knife is judged by crates/aibd too), a green baseline only in its
# run and only for a while (M2: ws-static is red on its own after 23:00), knives of one command stay
# together with fail-first (L1), a red / a timeout is never reused. Each knife breaks one of those
# rules and must turn its own test red. Unix only: the commit test runs git.
# RM11-RM20 (afb95 N1 / N2, 12-17): a link out of the tree leaves it not known (working tree and
# commit), and a bite from the ledger is said on every line a receipt is read from (reused=<n>).
# Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rs() { python3 -I scripts/knife.py crates/aib-knife/src/resume.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib "resume::tests::$3"; }
rn() { python3 -I scripts/knife.py crates/aib-knife/src/runner.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-knife --locked --lib "runner::tests::$3"; }
# RM0 control: a comment changes, every resume test stays green
cargo run -q --locked -p aib-xtask -- knife-control --name RM0 \
  --mark crates/aib-knife/src/resume.rs '/// What is under test ([`hash_whole_tree`], or a commit'"'"'s git tree); empty: not known, and' \
  --run 'test resume::tests::=14' \
  -- cargo test -p aib-knife --locked --lib resume::tests
# RM1 (M1) the hash leaves out every src folder: a page knife keeps its BIT after crates/aibd/src changed
rs '            if matches!(name, ".git" | "target" | "node_modules") {' \
   '            if matches!(name, ".git" | "target" | "node_modules" | "src") { // knife' \
  a_page_knife_bit_is_not_reused_once_the_server_crate_changed
# RM2 a tree not known (empty hash) lets a BIT recorded on an unknown tree stand
rs '                if current_hash.is_empty() || prev.tree_hash != current_hash {' \
   '                if (current_hash.is_empty() && false) || prev.tree_hash != current_hash { // knife' \
  a_bit_on_a_tree_not_known_is_never_reused
# RM3 (M2) a green baseline stands however long ago it was green
rs '            .is_some_and(|&at| now.saturating_sub(at) <= BASELINE_FRESH_SECS)' \
   '            .is_some_and(|&at| now.saturating_sub(at) <= BASELINE_FRESH_SECS || at > 0) // knife' \
  a_green_baseline_stands_only_in_its_run_and_only_for_a_while
# RM4 a red knife is reused as if it bit
rs '            _ => ResumeState::FailMustRerun,' \
   '            _ => ResumeState::BitReusable { prev_secs: prev.total_secs }, // knife' \
  red_and_timeout_are_never_reused_and_sort_first
# RM5 a knife stopped by SIGTERM / timeout is a new knife, not first in line
rs '            "TIMEOUT" => ResumeState::TimeoutBreakpoint,' \
   '            "TIMEOUT" => ResumeState::NewKnife, // knife' \
  red_and_timeout_are_never_reused_and_sort_first
# RM6 the knife in flight at SIGTERM is not written down
rs '            g.take()' '            g.take().filter(|_| false) // knife' \
  cumulative_shard_progress_and_sigterm_timeout_and_compaction
# RM7 a BIT stands past its TTL
rs '                    if age > self.cfg.ttl_secs {' \
   '                    if age > self.cfg.ttl_secs && age == 0 { // knife' \
  a_bit_stands_only_with_the_cache_on_and_inside_the_ttl
# RM8 a BIT stands with the tree cache off (9ad07: off until M1 / M2 are in)
rs '                    } else if self.cfg.tree_cache_on {' \
   '                    } else if self.cfg.tree_cache_on || prev.total_secs >= 0.0 { // knife' \
  a_bit_stands_only_with_the_cache_on_and_inside_the_ttl
# RM9 (L1) fail-first splits the knives of one command, one baseline per switch
rn '        match by_cmd.iter_mut().find(|(c, _)| *c == cmd) {' \
   '        match by_cmd.iter_mut().find(|(c, _)| *c == cmd && !ledger.cfg.fail_first_on) { // knife' \
  knives_of_one_command_stay_together_inside_each_fail_first_rank
# RM10 (M1) a commit is named by what is checked out, not by its own tree
rn '            let t = git_tree_sha(repo, sha);' \
   '            let t = git_tree_sha(repo, "HEAD") + &sha[..0]; // knife' \
  a_commit_is_named_by_its_own_tree_not_by_the_checkout
# RM11 (M1) what is not a tree id (a failed rev-parse echoes "<sha>^{tree}") still names a tree. Since
# afb95 N2 the link check refuses it too (git ls-tree fails on it), so this knife takes both off.
rn $'                && t.bytes().all(|b| b.is_ascii_hexdigit())\n                && git_tree_links_stay_inside(repo, &t)' \
   $'                || t.bytes().all(|b| b.is_ascii_hexdigit()) // knife\n                && (git_tree_links_stay_inside(repo, &t) || true)' \
  a_commit_is_named_by_its_own_tree_not_by_the_checkout
# RM12 (afb95 N2) a working tree with a link out of the root is still known (and its BIT reused)
rs '                    Ok(t) if t.starts_with(croot) => {}' \
   '                    Ok(t) if t.starts_with(croot) || t.is_absolute() => {} // knife' \
  a_link_out_of_the_tree_makes_it_not_known_and_nothing_is_reused
# RM13 (afb95 N2) a link that does not resolve (dangling, or out) is hashed by a word and the tree known
rs '                    _ => return Err(()),' \
   '                    _ => h.update(b"\0dangling"), // knife' \
  a_link_out_of_the_tree_makes_it_not_known_and_nothing_is_reused
# RM14 (afb95 N2) a commit's links are not looked at
rn '                && git_tree_links_stay_inside(repo, &t)' \
   '                && (git_tree_links_stay_inside(repo, &t) || !t.is_empty()) // knife' \
  a_commit_with_a_link_out_of_its_tree_is_not_known
# RM15 (afb95 N2) a link climbing above the root from its folder reads as inside
rn '                if depth < 0 {' \
   '                if depth < -1 { // knife' \
  a_link_target_is_inside_only_when_it_never_climbs_out
# RM16 (afb95 N2) an absolute or drive-letter target reads as inside
rn "    if t.is_empty() || t.starts_with('/') || t.as_bytes().get(1) == Some(&b':') {" \
   "    if t.is_empty() || (t.starts_with('/') && t.len() > 99) || t.as_bytes().get(1) == Some(&b':') { // knife" \
  a_link_target_is_inside_only_when_it_never_climbs_out
# RM17 (afb95 N1) a bite from the ledger is not counted: the FILE / RUN lines say reused=0
python3 -I scripts/knife.py crates/aib-knife/src/runner.rs '                g.reused += 1;' \
  '                g.reused += usize::from(g.reused > 99); // knife' \
  --expect-fail a_bite_from_the_ledger_is_said_apart_and_never_hides_in_all_bit \
  -- cargo test -p aib-knife --locked --test reused a_bite_from_the_ledger_is_said_apart_and_never_hides_in_all_bit
# RM18 (afb95 N1) an all-bit script with bites from the ledger says plain ALL-BIT
rn '        FileVerdict::AllBit if reused > 0 => format!("ALL-BIT(reused {reused})"),' \
   '        FileVerdict::AllBit if reused > 99 => format!("ALL-BIT(reused {reused})"), // knife' \
  a_verdict_says_when_bites_came_from_the_ledger
# RM19 (afb95 N1) the run says nothing about bites from the ledger
python3 -I scripts/knife.py crates/aib-knife/src/runner.rs '    if reused > 0 {' \
  '    if reused > 99 { // knife' \
  --expect-fail a_bite_from_the_ledger_is_said_apart_and_never_hides_in_all_bit \
  -- cargo test -p aib-knife --locked --test reused a_bite_from_the_ledger_is_said_apart_and_never_hides_in_all_bit
# RM20 (afb95 N1) a script's SUMMARY says nothing about bites from the ledger
python3 -I scripts/knife.py crates/aib-knife/src/runner.rs '    if out.reused > 0 {' \
  '    if out.reused > 99 { // knife' \
  --expect-fail a_bite_from_the_ledger_is_said_apart_and_never_hides_in_all_bit \
  -- cargo test -p aib-knife --locked --test reused a_bite_from_the_ledger_is_said_apart_and_never_hides_in_all_bit
# RM21 (9ad07 12-18) the ledger row drops what the run said failed: a receipt cannot hold a bite
# against the reason its knife expects without the run's .out
rs '                "failed": failed,' \
   '                "failed": &failed[..0], // knife' \
  a_row_keeps_what_its_run_said_failed
# RM22 (9ad07 12-18) the run hands the ledger nothing of what failed
python3 -I scripts/knife.py crates/aib-knife/src/runner.rs '                &v.failed,' \
  '                &v.failed[..0], // knife' \
  --expect-fail a_ledger_row_says_what_failed_in_its_run \
  -- cargo test -p aib-knife --locked --test failed_row a_ledger_row_says_what_failed_in_its_run
# RM23 (afb95 R1) any word after reason: goes into the ledger, a path or a value too
rs '        if !named(n) {' \
   '        if !named(n) && false { // knife' \
  a_reason_that_is_not_a_name_never_goes_into_the_ledger
# RM24 (afb95 R1) the same reason is kept as often as it was said
rs '        } else if kept.iter().any(|k| k == n) {' \
   '        } else if kept.iter().any(|k| k == n) && false { // knife' \
  a_reason_said_twice_is_kept_once
# RM25 (afb95 R1) no cap on how many reasons a row keeps
rs '        } else if kept.len() < FAILED_MAX {' \
   '        } else if kept.len() < FAILED_MAX || true { // knife' \
  at_most_thirty_two_reasons_are_kept_and_the_rest_counted
