#!/usr/bin/env bash
# aib-knives: os=unix
# A claude seat that restarts keeps its conversation (`--resume`) unless it was moved to another
# account's folder that lacks its transcript (18992 REVIEW rejoin 12-15: pv21 looked in AIB's
# home when there was no such folder and flipped every restart to a new conversation).
# Each knife, broken, turns its own test red. Run from the repo root.
# set -u, no -e: read every KNIFE-MISS line, not only the exit code.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
rj() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
        --expect-fail a_running_seat_comes_back_with_its_conversation_after_aibd_restarts \
        -- cargo test -p aibd --locked --test rejoin || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS seats.rs (rejoin): $1" >&2; }; }
ru() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
        --expect-fail only_a_seat_moved_to_an_account_folder_without_its_transcript_starts_anew \
        -- cargo test -p aibd --locked --lib seats::tests::only_a_seat_moved_to_an_account_folder_without_its_transcript_starts_anew || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS seats.rs (unit): $1" >&2; }; }
rd() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
        --expect-fail the_default_claude_folder_is_claude_config_dir_else_the_users_home \
        -- cargo test -p aibd --locked --lib seats::tests::the_default_claude_folder_is_claude_config_dir_else_the_users_home || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS seats.rs (default folder): $1" >&2; }; }
# CR1 CLAUDE_CONFIG_DIR is not read: the kept turns are looked for elsewhere and the restart
# flips to a new conversation (reason: resume_flipped_to_new)
rj '    lookup("CLAUDE_CONFIG_DIR")' '    lookup("CLAUDE_CONFIG_DIR_GONE_9AD07")'
# CR4 the default folder is AIB's home again, not the user's (reason: not_users_home)
rd '        .or_else(|| home_dir(&lookup).map(|h| h.join(".claude")))' '        .or_else(|| lookup("EZ2_AIB_HOME").map(|h| std::path::PathBuf::from(h).join(".claude")))'
# CR5 no folder known flips anyway (reason: own_folder_flipped)
ru $'    let Some(dir) = dir else {\n        return false;' $'    let Some(dir) = dir else {\n        return true;'
# CR2 a kept transcript is not seen: the seat flips anyway (reason: kept_transcript_flipped)
ru '        .any(|e| e.path().join(&fname).is_file())' '        .any(|e| e.path().join(&fname).is_dir())'
# CR3 a folder with no transcript keeps --resume (reason: no_projects_kept)
ru '    !std::fs::read_dir(dir.join("projects"))' '    std::fs::read_dir(dir.join("projects"))'
# CR0 the control: a change to a comment only must leave both tests green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name CR0 \
  --mark crates/aibd/src/seats.rs '/// Request bodies for seats are small.' \
  --run 'test a_running_seat_comes_back_with_its_conversation_after_aibd_restarts=1' --tail a_running_seat \
  -- cargo test -p aibd --locked --test rejoin \
  --then --run 'test seats::tests::only_a_seat_moved_to_an_account_folder_without_its_transcript_starts_anew=1' --tail only_a_seat_moved \
  -- cargo test -p aibd --locked --lib seats::tests::only_a_seat_moved_to_an_account_folder_without_its_transcript_starts_anew \
  --then --run 'test seats::tests::the_default_claude_folder_is_claude_config_dir_else_the_users_home=1' --tail the_default_claude \
  -- cargo test -p aibd --locked --lib seats::tests::the_default_claude_folder_is_claude_config_dir_else_the_users_home || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS CR0 control" >&2; }
if [ -n "$KNIFE_MISS" ]; then echo "knives-claude-resume-dir: ${#KNIFE_MISS} 把沒咬" >&2; exit 1; fi
echo "knives-claude-resume-dir: 全咬"
