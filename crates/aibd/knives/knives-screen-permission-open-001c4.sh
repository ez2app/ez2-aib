#!/usr/bin/env bash
# aib-knives: os=unix
# PO1–PO18 (001c4 12-09; 5b560: the owner 「按一下就自動跳出 Mac 設定」): 「打開螢幕錄製設定」 asks the system
# (CGRequestScreenCaptureAccess) and opens the Screen Recording pane only when a person presses it on the
# built-in page in this pairing: never when a picture is taken, never on its own, never for a seat token or
# a carried pairing; listed on macOS only. Each, broken, turns its test red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sys() { python3 -I scripts/knife.py crates/aib-sys/src/capture.rs "$1" "$2" \
  --expect-fail only_asking_for_the_settings_calls_the_system_request \
  -- cargo test -p aib-sys --locked --lib capture::tests::only_asking_for_the_settings_calls_the_system_request; }
sc() { python3 -I scripts/knife.py crates/aibd/src/screen_capture.rs "$1" "$2" \
  --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "screen_capture::tests::$3"; }
si() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
  --expect-fail the_settings_button_is_the_built_in_pages_only_and_macos_only \
  -- cargo test -p aibd --locked --test screen_capture the_settings_button_is_the_built_in_pages_only_and_macos_only; }
sysd() { python3 -I scripts/knife.py crates/aib-sys/src/capture.rs "$1" "$2" \
  --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "screen_capture::tests::$3"; }
mn() { python3 -I scripts/knife.py crates/aibd/src/main.rs "$1" "$2" \
  --expect-fail the_hidden_preflight_argument_only_answers_in_its_exit_code \
  -- cargo test -p aibd --locked --test screen_capture the_hidden_preflight_argument_only_answers_in_its_exit_code; }
pg() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PO1 reading the permission (every 📸) also asks the system (reason: request_called_elsewhere)
sys '        unsafe { CGPreflightScreenCaptureAccess() }' '        unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() }'
# PO2 a picture without the permission asks the system by itself (reason: asked_elsewhere)
sc '        Outcome::PermissionNeeded => Err("screen_permission_needed"),' '        Outcome::PermissionNeeded => Err(capture_start(aib_sys::capture::MODE_ASK).map_or("screen_permission_needed", |_| "screen_permission_needed")),' only_the_settings_press_asks_the_system
# PO3 the pane not opening is told as opened (reason: open_failed expected)
sc '    got.map_err(|()| "open_failed")' '    got.map_err(|()| "open_failed").or(Ok(false))' the_settings_open_only_on_a_press_on_macos_and_through_its_gate
# PO4 listed on the wrong platform (reason: settings_listed_on_the_wrong_platform)
si '            *a != crate::screen_capture::PERMISSION_OPEN || crate::screen_capture::listed_here()' '            *a != crate::screen_capture::PERMISSION_OPEN || !crate::screen_capture::listed_here()'
# PO5 a pairing carried over an update opens the pane (reason: carried_opened)
si '            if page.carried || user_page_takes_none {' '            if false && (page.carried || user_page_takes_none) {'
# PO6 the button runs the crosshair instead (reason: permopen_button)
pg "if (k === 'permopen') return ctPermOpen();" "if (k === 'permopen') return ctShot();"
# PO7 pressing 📸 also opens the settings by itself (reason: permopen_called_elsewhere)
pg "    CT.note = ''; CT.shooting = true; render();" "    CT.note = ''; CT.shooting = true; render(); act('screen_permission_open', {}).catch(() => {});"
# PO8 no button when the permission is missing (reason: perm_word)
pg "      CT.perm = (code === 'screen_permission_needed' || code === 'aibd_has_screen_permission') && ctHas('screen_permission_open');" "      CT.perm = (code === 'screen_permission_needed' || code === 'aibd_has_screen_permission') && false && ctHas('screen_permission_open');"
# PO9 an opener that ended badly is told as opened (reason: failed_said_opened; 18992 REVIEW r7 N2)
sc '            Ok(Some(st)) if st.success() => return Ok(false),' '            Ok(Some(st)) if st.success() || true => return Ok(false),' a_stuck_opener_is_killed_at_its_limit_and_the_press_ends
# PO10–PO17 (5b560 12-09, the owner's r7 test: ticked AIB, 📸 still 403; aibd's own read keeps its start-time answer):
# the permission is read in a fresh aibd each press; aibd's own read only when that cannot answer
# PO10 a fresh "not allowed" let through (reason: fresh_no_let_through)
sc '        Fresh::No => false,' '        Fresh::No => true,' a_fresh_read_decides_and_its_own_read_only_when_it_cannot
# PO11 aibd's own (old) read used over the fresh "allowed" (reason: own_read_used_over_the_fresh_one)
sc '        Fresh::Yes => true,' '        Fresh::Yes => own(),' a_fresh_read_decides_and_its_own_read_only_when_it_cannot
# PO12 any other exit code taken as "not allowed" (reason: other_code_taken_as_an_answer)
sc '                } else if code == Some(i32::from(aib_sys::capture::PREFLIGHT_NO)) {' '                } else if code != Some(i32::from(aib_sys::capture::PREFLIGHT_YES)) {' the_fresh_reads_exit_code_is_read_and_a_stuck_one_is_killed
# PO13 a read that never ends taken as "allowed" at its limit (reason: stuck_read_taken_as_an_answer)
sc '            return Fresh::Unknown;' '            return Fresh::Yes;' the_fresh_reads_exit_code_is_read_and_a_stuck_one_is_killed
# PO14 📸 back on aibd's own read (reason: shot_reads_its_own_permission)
sc '            may_shoot(fresh_here(), aib_sys::capture::allowed, capture_fresh)' '            may_shoot(Fresh::Unknown, aib_sys::capture::allowed, capture_fresh)' both_presses_read_the_permission_in_a_fresh_aibd
# PO15 the settings press never sees a tick made since aibd started (reason: open_reads_its_own_permission)
sc '            let allowed = capture_fresh() == Fresh::Yes;' '            let allowed = false && capture_fresh() == Fresh::Yes;' both_presses_read_the_permission_in_a_fresh_aibd
# PO16 the fresh aibd started with another argument (reason: yes_not_read)
sysd '        .arg(PREFLIGHT_ARG)' '        .arg(PREFLIGHT_ARG).arg("--")' the_fresh_reads_exit_code_is_read_and_a_stuck_one_is_killed
# PO17 the hidden argument answers another code (reason: preflight_code)
mn '        return ExitCode::from(aib_sys::capture::preflight_exit_code());' '        return ExitCode::from(aib_sys::capture::preflight_exit_code() + 1);'
# PO18 pressed the settings button and still refused: no 「確認 aib-capture 已打勾」 (reason: restart_word)
pg "      CT.permAsked = !(r && r.allowed === true);" "      CT.permAsked = false && !(r && r.allowed === true);"
