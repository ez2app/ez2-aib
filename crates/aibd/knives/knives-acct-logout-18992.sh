#!/usr/bin/env bash
# aib-knives: os=unix
# LOK1–LOK19 (18992 12-09; r9-3 per-account logout, afb95 OPINION-acct-use-and-logout-afb95-1209 B,
# 5b560 12-09, VERIFY-b0-logout-hooks-18992-1209): codex only; refused while a seat runs on the
# account; a keyring store never run; the provider's own logout with fixed args, in the account's
# folder, a clean environment; claude only on Windows' first account, codex only on the Mac; logged out only when the login file is gone; this page only.
# os=unix: LO4 / LO5 use symlinks and a shell script (Windows not_yet_windows_verified).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
lo() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$2" "$3" \
  --expect-fail "account_relay::tests::$1" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::$1"; }
# LOK1 a live seat whose record is not read lets the logout run (reason: unread_seat_not_counted)
lo a_logout_counts_the_seats_on_that_account '            None => true,' '            None => false,'
# LOK2 another family's seat counted (reason: other_family_counted)
lo a_logout_counts_the_seats_on_that_account '                p == family_name' '                (p == family_name || true)'
# LOK3 the first account's seats not counted (reason: first_account_seats_wrong)
lo a_logout_counts_the_seats_on_that_account '                        .map_or(id == first_id(family_name), |x| x == id)' '                        .map_or(id != first_id(family_name), |x| x == id)'
# LOK4 a keyring store run (5b560; reason: keyring_store_run)
lo a_logout_runs_only_where_the_login_is_its_own_file '        !file' '        !file && compact.contains("keyring")'
# LOK5 HOME not the account's (reason: home_not_account)
lo a_logout_gets_only_the_account_s_home_and_folder '        ("HOME".into(), home.as_os_str().to_owned()),' '        ("HOME".into(), dir.unwrap_or(home).as_os_str().to_owned()),'
# LOK6 one more variable handed over (reason: env_not_clean)
lo a_logout_gets_only_the_account_s_home_and_folder '        ("TERM".into(), "dumb".into()),' '        ("TERM".into(), "dumb".into()), ("USER".into(), "x".into()),'
# LOK7 claude's logout run where it is not measured: a Mac's keychain, Linux, another account (5b560, afb95 M3; reason: claude_run_unmeasured)
lo a_logout_gets_only_the_account_s_home_and_folder '        ("claude", _, _) => false,' '        ("claude", _, _) => !os.is_empty(),'
# LOK8 a link in the login file's place read as logged out (reason: link_seen_as_gone)
lo logged_out_is_the_login_file_gone '    dir.join(lo.login_file)' '    std::fs::read_link(dir.join(lo.login_file)).unwrap_or_else(|_| dir.join(lo.login_file))'
# LOK9 a link taken as the account's folder (afb95 B; reason: link_taken_as_folder)
lo logged_out_is_the_login_file_gone '    p.symlink_metadata().is_ok_and(|m| m.file_type().is_dir())' '    p.metadata().is_ok_and(|m| m.file_type().is_dir())'
# LOK10 aibd's environment handed to the logout (afb95 B; reason: env_leaked)
lo the_logout_runs_fixed_in_the_folder_with_the_clean_env '        .env_clear() // nothing of aibd'"'"'s (afb95 B)' '        .env_remove("AIBD_LOK10")'
# LOK11 run outside the account's folder (reason: not_in_folder)
lo the_logout_runs_fixed_in_the_folder_with_the_clean_env '        .current_dir(dir)' '        .current_dir(prog.parent().unwrap_or(dir))'
# LOK12 other args (afb95 B; reason: args_not_fixed)
lo the_logout_runs_fixed_in_the_folder_with_the_clean_env '    c.args(lo.args)' '    c.args(lo.args.iter().chain(["--all"].iter()))'
# LOK14 claude's login file not its own (reason: claude_file_wrong)
lo logged_out_is_the_login_file_gone '        login_file: ".credentials.json",' '        login_file: "auth.json",'
# LOK15 claude's first account moved to a folder variable (reason: claude_first_moved)
lo a_logout_gets_only_the_account_s_home_and_folder '    if let Some(d) = dir {' '    if let Some(d) = dir.or(Some(home)) {'
# LOK18 codex's logout run where it is not measured, Windows / Linux (5b560 12-09 r2; reason: codex_run_unmeasured)
lo a_logout_gets_only_the_account_s_home_and_folder '        ("codex", _, _) => false,' '        ("codex", _, _) => !os.is_empty(),'
# LOK19 the window words grow past what the window shows whole (afb95 M4; reason: window_words_cut)
lo the_logout_window_words_are_never_cut '        "登出 {provider}「{label}」:刪除本機登入(含 API key){}",' '        "登出 {provider} 帳號「{label}」。這台存的登入(含 API key)會刪掉{}",'
# LOK16 the logout not in a group of its own: at the limit a node shell's program outlives it (afb95 M1; reason: not_own_group)
lo the_logout_runs_fixed_in_the_folder_with_the_clean_env '    std::os::unix::process::CommandExt::process_group(&mut c, 0);' '    let _ = &mut c;'
# LOK17 a quoted key names a keyring store (afb95 L1; reason: keyring_store_run)
lo a_logout_runs_only_where_the_login_is_its_own_file "        if t.starts_with('#') || !t.contains(KEY) {" "        if t.starts_with('#') || !t.starts_with(KEY) {"
# LOK13 a user folder page or a carried pairing logs an account out (reason: a_user_page_or_a_carried_pairing_logs_out)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs '            if logout_not_from_this_page {' '            if logout_not_from_this_page && false {' \
  --expect-fail seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only
echo "knives-acct-logout: 全咬"
