#!/usr/bin/env bash
# aib-knives: os=unix
# PO1–PO9 (001c4 12-09; 5b560: the owner 「按一下就自動跳出 Mac 設定」): 「打開螢幕錄製設定」 asks the system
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
pg() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PO1 reading the permission (every 📸) also asks the system (reason: request_called_elsewhere)
sys '        unsafe { CGPreflightScreenCaptureAccess() }' '        unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() }'
# PO2 a picture without the permission asks the system by itself (reason: asked_elsewhere)
sc '        Outcome::PermissionNeeded => Err("screen_permission_needed"),' '        Outcome::PermissionNeeded => Err(aib_sys::capture::ask_and_open_settings().map_or("screen_permission_needed", |_| "screen_permission_needed")),' only_the_settings_press_asks_the_system
# PO3 the pane not opening is told as opened (reason: open_failed expected)
sc '    got.map_err(|()| "open_failed")' '    got.map_err(|()| "open_failed").or(Ok(false))' the_settings_open_only_on_a_press_on_macos_and_through_its_gate
# PO4 listed on the wrong platform (reason: settings_listed_on_the_wrong_platform)
si '            *a != crate::screen_capture::PERMISSION_OPEN || crate::screen_capture::listed_here()' '            *a != crate::screen_capture::PERMISSION_OPEN || !crate::screen_capture::listed_here()'
# PO5 a pairing carried over an update opens the pane (reason: carried_opened)
si '            if page.carried || user_page_takes_none {' '            if false && (page.carried || user_page_takes_none) {'
# PO6 the button runs the crosshair instead (reason: permopen_button)
pg "if (k === 'permopen') return ctPermOpen();" "if (k === 'permopen') return ctShot();"
# PO7 pressing 📸 also opens the settings by itself (reason: permopen_called_elsewhere)
pg "    CT.perm = false; CT.note = '在螢幕上拖框選一塊(按空白鍵改選視窗、Esc 取消)…'; render();" "    CT.perm = false; CT.note = '在螢幕上拖框選一塊(按空白鍵改選視窗、Esc 取消)…'; render(); act('screen_permission_open', {}).catch(() => {});"
# PO8 no button when the permission is missing (reason: perm_word)
pg "      CT.perm = code === 'screen_permission_needed' && ctHas('screen_permission_open');" "      CT.perm = code === 'screen_permission_needed' && false && ctHas('screen_permission_open');"
# PO9 an opener that ended badly is told as opened (reason: failed_said_opened; 18992 REVIEW r7 N2)
sc '            Ok(Some(st)) if st.success() => return Ok(false),' '            Ok(Some(_)) => return Ok(false),' a_stuck_opener_is_killed_at_its_limit_and_the_press_ends
