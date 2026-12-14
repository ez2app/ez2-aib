#!/usr/bin/env bash
# aib-knives: os=any
# AB1–AB19 (001c4 12-14, DESIGN-agy-work-001c4-1214 part 1): the two boxes of an agy work seat.
# Each, broken, turns its own test red. Run from the repo root. AB1–AB10 and AB16–AB18 need macOS's sandbox.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "crates/aibd/src/agy_box$1" "$2" "$3" --expect-fail "agy_box::tests::$4" \
        -- cargo test -p aibd --locked --lib "agy_box::tests::$4"; }
case "$(uname -s)" in Darwin)
# AB1 the brain starts any program
k _brain.sb '(allow process-exec (literal (param "AGY")))' '(allow process-exec*) (allow file-read* (subpath "/usr/bin") (subpath "/bin") (literal (param "AGY")))' in_the_sandbox::the_brain_holds
# AB2 the brain reads every file, the login and the keys with it
k _brain.sb '(allow file-read* (literal (param "AGY")))' '(allow file-read* (literal (param "AGY")) (subpath "/private"))' in_the_sandbox::the_brain_holds
# AB3 the brain reaches every port of this machine (aibd's with them)
k _brain.sb '(allow process-exec (literal (param "AGY")))' '(allow process-exec (literal (param "AGY"))) (allow network-outbound (remote ip "localhost:*"))' in_the_sandbox::the_brain_holds
# AB4 too tight: the brain does not reach the seat's tools and the tunnel
k .rs '        [HEAD, BRAIN, &ports].concat(),' '        [HEAD, BRAIN, ports.get(..0).unwrap_or_default()].concat(),' in_the_sandbox::the_brain_holds
# AB5 the hands read the person's home
k _hands.sb '(allow process-exec*)' '(allow process-exec*) (allow file-read* (subpath "/private"))' in_the_sandbox::the_hands_hold
# AB6 the hands write git's own files
k _hands.sb '(regex #"/[.][gG][iI][tT](/|$)") ' '' in_the_sandbox::the_hands_hold
# AB7 the hands write the folder Claude reads its set-up from
k _hands.sb ' (regex #"/[.][cC][lL][aA][uU][dD][eE](/|$)")' '' in_the_sandbox::the_hands_hold
# AB16 only the project's own .git is closed, not one further down
k _hands.sb '(regex #"/[.][gG][iI][tT](/|$)")' '(subpath (string-append (param "WORK") "/.git"))' in_the_sandbox::the_hands_hold
# AB17 the hands write .agents
k _hands.sb '(regex #"/[.][aA][gG][eE][nN][tT][sS](/|$)") ' '' in_the_sandbox::the_hands_hold
# AB18 the hands read other programs' words and environment (a seat's pass is in there)
k _head.sb '(deny process-info*)' '(allow process-info*)' in_the_sandbox::the_hands_hold
# AB8 the hands reach this machine's ports
k _hands.sb '(allow system-sched)' '(allow system-sched) (allow network-outbound (remote ip "localhost:*"))' in_the_sandbox::the_hands_hold
# AB9 the hands listen on a port
k _hands.sb '(allow system-sched)' '(allow system-sched) (allow network-bind (local ip "localhost:*")) (allow network-inbound (local ip "localhost:*"))' in_the_sandbox::the_hands_hold
# AB10 the hands ask any system service (the keychain, the program starter)
k _head.sb '(allow mach-lookup (global-name "com.apple.system.opendirectoryd.libinfo")' '(allow mach-lookup) (allow mach-lookup (global-name "com.apple.system.opendirectoryd.libinfo")' in_the_sandbox::the_hands_hold
# AB19 the brain writes its settings.json
k _brain.sb '(deny file-write* (literal (param "SETTINGS")))' '' in_the_sandbox::the_brain_holds
;; esac
case "$(uname -s)" in Darwin | Linux)
# AB11 a macOS nobody measured gets a box
k .rs '    if macos_ok(version) {' '    if macos_ok(version) || !version.is_empty() {' no_measured_macos_no_box
# AB12 not macOS: the words are made all the same
k .rs '    let Some(version) = macos else {' '    let Some(version) = macos.or(Some("15.0")) else {' no_measured_macos_no_box
# AB13 a project folder that holds the person's home
k .rs '        if others.chain(outside).any(|b| b.starts_with(a)) {' \
      '        if others.chain(outside.get(..0).unwrap_or_default()).any(|b| b.starts_with(a)) {' a_folder_that_opens_more_is_refused
# AB14 a path goes into the rules' own text
k .rs '    let mut out: Vec<OsString> = vec![SANDBOX_EXEC.into(), "-p".into(), rules.into()];' '    let rules = paths.iter().fold(rules, |r, (_, p)| format!("{r}; {}", p.display())); let mut out: Vec<OsString> = vec![SANDBOX_EXEC.into(), "-p".into(), rules.into()];' paths_stay_out_of_the_rules_and_each_name_is_given
# AB15 a link in the place of the seat's folder is followed
k .rs '        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}' '        Ok(m) if m.is_dir() || m.file_type().is_symlink() => {}' a_state_folder_is_the_seats_own_kept_and_never_a_link
;; esac
