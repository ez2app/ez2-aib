#!/usr/bin/env bash
# aib-knives: os=any
# ROW1–ROW9 (18992 12-19; DESIGN-relay-wait-and-carry r1 §2.1, afb95 L1, aeb5c P2): the file
# watcher the Claude CLI keeps (git … fsmonitor--daemon run) does not keep a seat from its
# relay; any other git, a git whose command line was not read, and what runs beside or under
# the watcher do. The log names what a seat waits for, names only, five at most.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test name written out: the knife contract reads only $1..$9
k() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::the_clis_own_file_watcher_is_not_the_seats_work \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_clis_own_file_watcher_is_not_the_seats_work; }
# ROW1 the watcher counted: the seat waits for ever (reason: own_watcher_counted)
k '                work.extend((!cli_own(name, argv)).then(|| name.clone()));' '                work.extend((!cli_own(name, argv) || !name.is_empty()).then(|| name.clone()));'
# ROW2 every git taken as the watcher (reason: work_taken_as_the_watcher git status)
k '            _ => return a == "fsmonitor--daemon",' '            _ => return a == "fsmonitor--daemon" || !a.is_empty(),'
# ROW3 a command that only begins with the word taken as it (reason: work_taken_as_the_watcher git fsmonitor--daemon-x run)
k '            _ => return a == "fsmonitor--daemon",' '            _ => return a.starts_with("fsmonitor--daemon"),'
# ROW4 any program given the word taken as it (reason: work_taken_as_the_watcher notgit)
k '    if !is_git(name) {' '    if !is_git(name) && name.is_empty() {'
# ROW5 the value of a git option read as its command (reason: own_watcher_counted git -c)
k '                args.next();' '                let _ = args.clone().next();'
# ROW6 a git whose command line was not read taken as the watcher (reason: unread_command_line_taken_as_the_watcher)
k '    let mut args = argv.iter().skip(1).map(String::as_str);' '    if argv.is_empty() { return true; } let mut args = argv.iter().skip(1).map(String::as_str);'
# ROW7 what runs under the watcher not counted (reason: work_under_the_watcher_missed)
k '            todo.push((*c, under_shell || sh));' '            if !cli_own(name, argv) { todo.push((*c, under_shell || sh)); }'
# ROW8 the Windows name of git not known (reason: own_watcher_counted git.exe)
k '    n.strip_suffix(".exe").unwrap_or(&n) == "git"' '    n.strip_suffix(".exe").map_or(n.as_str(), |_| n.as_str()) == "git"'
# ROW9 every name put in the log (reason: work_names_not_bounded)
k '        if out.len() < 5 && !out.contains(&n) {' '        if out.len() < 500 && !out.contains(&n) {'
echo "knives-relay-own-watcher: 全咬"
