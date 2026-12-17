#!/usr/bin/env bash
# aib-knives: os=unix
# ACR1–ACR16 (18992 12-18; DESIGN-r45-crlf-author-dirty-001c4-1217 甲 + r1, afb95
# REVIEW-r45-crlf): on Windows aibd's git says the person's own core.autocrlf, read once by the
# person's git, so a tree their git wrote with CRLF does not read as all changed. Only true /
# false / input (and N1's aliases) are given; anything else adds nothing and logs
# autocrlf_unread; on macOS / Linux the argv is word for word as before and nothing is asked.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ac() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_worktree::tests::$3"; }
# ACR1 1 is not taken as true
ac '        "yes" | "on" | "1" => "true",' '        "yes" | "on" => "true",' \
   the_persons_autocrlf_is_taken_as_one_of_three_words_only
# ACR2 0 is not taken as false
ac '        "no" | "off" | "0" => "false",' '        "no" | "off" => "false",' \
   the_persons_autocrlf_is_taken_as_one_of_three_words_only
# ACR3 input is not one of the words
ac 'pub(crate) const AUTOCRLF: [&str; 3] = ["true", "false", "input"];' \
   'pub(crate) const AUTOCRLF: [&str; 3] = ["true", "false", "inpt"];' \
   the_persons_autocrlf_is_taken_as_one_of_three_words_only
# ACR4 the answer is not trimmed
ac '    let w = one.trim().to_ascii_lowercase();' '    let w = one.to_ascii_lowercase();' \
   the_persons_autocrlf_is_taken_as_one_of_three_words_only
# ACR5 an answer of more than one line is taken
ac "    if one.contains(['\\n', '\\r']) {" "    if one.contains(['\\n', '\\r']) && one.is_empty() {" \
   the_persons_autocrlf_is_taken_as_one_of_three_words_only
# ACR6 a word that only starts like a legal one (true; x) is taken
ac '    AUTOCRLF.iter().copied().find(|a| *a == w)' '    AUTOCRLF.iter().copied().find(|a| w.starts_with(*a))' \
   the_persons_autocrlf_is_taken_as_one_of_three_words_only
# ACR7 a value not taken does not say so (the autocrlf_unread line's why)
ac '            .ok_or("a value not taken"),' '            .ok_or("git did not answer"),' \
   the_persons_autocrlf_is_taken_as_one_of_three_words_only
# ACR8 git ending 1 with output is read as not set (quiet)
ac '        Some(1) if out.is_empty() => Ok(None),' '        Some(1) if out.len() < 9 => Ok(None),' \
   the_persons_autocrlf_is_taken_as_one_of_three_words_only
# ACR9 the word goes in without its -c
ac '        c.arg("-c").arg(format!("core.autocrlf={w}"));' '        c.arg(format!("core.autocrlf={w}"));' \
   each_word_adds_one_autocrlf_to_aibds_git_and_none_adds_nothing
# ACR10 no word still adds a line-end setting
ac '    if let Some(w) = eol {' '    if let Some(w) = eol.or(Some("false")) {' \
   each_word_adds_one_autocrlf_to_aibds_git_and_none_adds_nothing
# ACR11 macOS / Linux ask the person's setting too
ac '    let eol = if cfg!(windows) {' '    let eol = if cfg!(windows) || dir.is_absolute() {' \
   on_macos_and_linux_aibds_git_is_as_before_and_nothing_is_asked
# ACR12 the one read asks git for another key
ac '    .args(["config", "--get", "core.autocrlf"]);' '    .args(["config", "--get", "core.eol"]);' \
   the_one_read_asks_the_persons_git_in_their_repo
# ACR13 the one read takes git's answer as not set whatever it says
ac '    autocrlf_answer(code, &out).unwrap_or_else(|why| {' \
   '    autocrlf_answer(code, &out[..0]).unwrap_or_else(|why| {' \
   the_one_read_asks_the_persons_git_in_their_repo
# ACR14 the one read is given a variable other than HOME / USERPROFILE / SystemRoot
ac 'pub(crate) const AUTOCRLF_ENV: [&str; 3] = ["HOME", "USERPROFILE", "SystemRoot"];' \
   'pub(crate) const AUTOCRLF_ENV: [&str; 3] = ["HOME", "USERPROFILE", "PATH"];' \
   the_one_reads_command_has_its_own_env_and_args_only
# ACR15 the one read may start fsmonitor (the repo's own setting, a program)
ac $'\n        "core.fsmonitor=false",' $'\n        "core.fsmonitor=true",' \
   the_one_reads_command_has_its_own_env_and_args_only
# ACR16 the one read may reach the network
ac $'\n        "protocol.allow=never",\n        "--no-pager",' $'\n        "protocol.allow=always",\n        "--no-pager",' \
   the_one_reads_command_has_its_own_env_and_args_only
