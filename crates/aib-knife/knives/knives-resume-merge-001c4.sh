#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knife resume (agy's ledger, merged by 001c4 12-16 on 9ad07's plan): a BIT stands only on the
# whole tree it bit on (M1: a page knife is judged by crates/aibd too), a green baseline only in its
# run and only for a while (M2: ws-static is red on its own after 23:00), knives of one command stay
# together with fail-first (L1), a red / a timeout is never reused. Each knife breaks one of those
# rules and must turn its own test red. Unix only: the commit test runs git.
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
  --run 'test resume::tests::=9' \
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
# RM11 (M1) what is not a tree id ("" from a failed rev-parse) still names a tree
rn '            if t.len() >= 40 && t.bytes().all(|b| b.is_ascii_hexdigit()) {' \
   '            if t.len() >= 40 || t.bytes().all(|b| b.is_ascii_hexdigit()) { // knife' \
  a_commit_is_named_by_its_own_tree_not_by_the_checkout
