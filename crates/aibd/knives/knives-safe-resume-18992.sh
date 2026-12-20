#!/usr/bin/env bash
# aib-knives: os=unix
# RS1–RS3 (Andy 12-16 via 9ad07: after the r40x swap the safe seats 08fa8 / a74ea / 0ee26
# ended in a second on 再啟動, rc 1, "Session ID <id> is already in use."): a restart looks for
# the seat's conversation in every claude folder its claude may read, aibd's own and each
# account's, and resumes it when any has it. Run from the repo root; -eo pipefail like GitHub's
# `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rv() { python3 -I scripts/knife.py crates/aibd/src/revive.rs "$1" "$2" \
  --expect-fail "revive::tests::$3" \
  -- cargo test -p aibd --locked --lib "revive::tests::$3"; }
# RS1 a restart / rejoin reads aibd's own claude folder only (red on page_restart_started_anew)
python3 -I scripts/knife.py crates/aibd/src/revive.rs '                .map(|c| claude_dir_for(c, &cwd))' \
  '                .take(1).map(|c| claude_dir_for(c, &cwd))' \
  --expect-fail a_safe_seat_whose_turns_are_in_its_accounts_folder_resumes_them_on_restart_and_rejoin \
  -- cargo test -p aibd --locked --test seat_restart_account_folder a_safe_seat_whose_turns_are_in_its_accounts_folder_resumes_them_on_restart_and_rejoin
# RS2 a kept id is looked for in the first folder only (red on account_folder_not_read)
rv '    let has = |id: &str| dirs.iter().any(|d| d.join(format!("{id}.jsonl")).is_file());' \
   '    let has = |id: &str| dirs.iter().take(1).any(|d| d.join(format!("{id}.jsonl")).is_file());' \
   a_seat_resumes_only_a_conversation_claude_kept
# RS3 the newest is looked for in the first folder only (red on account_folder_newest_not_read)
rv '        .filter_map(|d| std::fs::read_dir(d).ok())' \
   '        .take(1).filter_map(|d| std::fs::read_dir(d).ok())' \
   a_seat_resumes_only_a_conversation_claude_kept
