#!/usr/bin/env bash
# aib-knives: os=macos   # SC19 bites only where the act is listed (macOS); the rest are unix
# SC1–SC23 (5b560 12-08: the 📸 crosshair first): aibd's screen_capture starts the system
# crosshair (/usr/sbin/screencapture -i) for the built-in page in this pairing only, one at a
# time, at most 6 a minute, and keeps the picture under aibd's name; aib-sys reads the file back
# never through a link, from aibd's own 0700 folder; Esc is cancelled, not an error. macOS only:
# the version lists the act there alone. Every test sets AIBD_TEST_SCREEN_DENY=1 or uses a fake,
# so no knife shows a crosshair. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
un() { python3 -I scripts/knife.py crates/aibd/src/screen_capture.rs "$1" "$2" \
  --expect-fail "screen_capture::tests::$3" \
  -- cargo test -p aibd --locked --lib "screen_capture::tests::$3"; }
sy() { python3 -I scripts/knife.py crates/aib-sys/src/capture.rs "$1" "$2" \
  --expect-fail "capture::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "capture::tests::$3"; }
it() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail "$4" \
  -- cargo test -p aibd --locked --test screen_capture "$4"; }
up() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_user_folder_page_never_captures_the_screen \
  -- cargo test -p aibd --locked --test screen_capture_userpage a_user_folder_page_never_captures_the_screen; }
# SC1 a seventh crosshair in a minute
un '        if started.len() >= PER_MINUTE {' \
   '        if started.len() > PER_MINUTE {' \
   six_a_minute_then_capture_rate_and_a_minute_later_again
# SC2 the minute never moves on
un '            .is_some_and(|t| now.saturating_duration_since(*t) >= WINDOW)' \
   '            .is_some_and(|t| now.saturating_duration_since(*t) > WINDOW)' \
   six_a_minute_then_capture_rate_and_a_minute_later_again
# SC3 a refusal is counted against the minute
un '            return Err("capture_rate");' \
   '            started.push_back(now); return Err("capture_rate");' \
   six_a_minute_then_capture_rate_and_a_minute_later_again
# SC4 the gate is never let go
un '        self.0.store(false, Ordering::Release);' \
   '        self.0.store(true, Ordering::Release);' \
   one_crosshair_at_a_time
# SC5 the gate let go before the crosshair is down
un '    let busy = gate.admit(Instant::now())?;' \
   '    let busy = gate.admit(Instant::now())?; busy.0.store(false, Ordering::Release);' \
   a_press_holds_the_gate_while_the_crosshair_is_up
# SC6 the crosshair without the permission
un '    allowed?; // not allowed: no crosshair' \
   '    allowed.or(Ok::<(), &'"'"'static str>(()))?; // not allowed: no crosshair' \
   no_permission_or_not_macos_never_starts_the_crosshair
# SC7 the crosshair where there is none
un '    if !here {' \
   '    if !here && false {' \
   no_permission_or_not_macos_never_starts_the_crosshair
# SC8 no pick in the limit is a failure
un '        Outcome::TimedOut => Ok(Kept::Cancelled("limit")),' \
   '        Outcome::TimedOut => Err("capture_failed"),' \
   esc_or_the_limit_is_cancelled_not_an_error_and_keeps_nothing
# SC9 Esc is a failure
un '        Outcome::Cancelled => Ok(Kept::Cancelled("esc")),' \
   '        Outcome::Cancelled => Err("capture_failed"),' \
   esc_or_the_limit_is_cancelled_not_an_error_and_keeps_nothing
# SC10 any value of the deny switch refuses (or none does)
un '    get(DENY_ENV).as_deref() == Some("1")' \
   '    get(DENY_ENV).is_some()' \
   only_deny_equals_one_refuses
# SC11 no file is not cancelled
sy '        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Taken::Cancelled),' \
   '        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(CaptureError::Failed(e.to_string())),' \
   no_file_or_an_empty_one_is_cancelled_and_a_png_is_read_once
# SC12 an empty file is not cancelled
sy '    if m.len() == 0 {' \
   '    if m.len() == 0 && false {' \
   no_file_or_an_empty_one_is_cancelled_and_a_png_is_read_once
# SC13 any file is a picture
sy '    if png_size(&b).is_none() {' \
   '    if png_size(&b).is_none() && false {' \
   no_file_or_an_empty_one_is_cancelled_and_a_png_is_read_once
# SC14 the file is read through a link
sy '        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)' \
   '        .custom_flags(libc::O_NONBLOCK)' \
   a_link_or_a_second_name_at_the_capture_name_is_not_ours_and_left
# SC15 a second name of another file is read
sy '    if !m.is_file() || m.uid() != me || m.nlink() != 1 {' \
   '    if !m.is_file() || m.uid() != me || m.nlink() == 0 {' \
   a_link_or_a_second_name_at_the_capture_name_is_not_ours_and_left
# SC16 a file not ours is removed (a link aibd did not make)
sy '    if !matches!(got, Err(CaptureError::NotOurs(_))) {' \
   '    if !matches!(got, Err(CaptureError::NotOurs(_))) || true {' \
   a_link_or_a_second_name_at_the_capture_name_is_not_ours_and_left
# SC17 a folder the group may enter
sy '    if !m.is_dir() || m.uid() != me || m.permissions().mode() & 0o077 != 0 {' \
   '    if !m.is_dir() || m.uid() != me || m.permissions().mode() & 0o007 != 0 {' \
   the_capture_folder_is_aibds_own_0700_folder_never_repaired
# SC18 a link to a folder is the folder
sy '    let m = std::fs::symlink_metadata(dir).map_err(|e| CaptureError::Failed(e.to_string()))?;' \
   '    let m = std::fs::metadata(dir).map_err(|e| CaptureError::Failed(e.to_string()))?;' \
   the_capture_folder_is_aibds_own_0700_folder_never_repaired
# SC19 the page is not told the crosshair on macOS
it crates/aibd/src/seat_input.rs \
   '        .filter(|a| *a != crate::screen_capture::KIND || crate::screen_capture::listed_here())' \
   '        .filter(|a| *a != crate::screen_capture::KIND && crate::screen_capture::listed_here())' \
   the_page_is_told_the_crosshair_on_macos_only_and_without_permission_why
# SC20 a body with a path or arguments goes on
it crates/aibd/src/screen_capture.rs \
   '        .is_some_and(|o| o.keys().all(|k| k == "type"));' \
   '        .is_some_and(|o| o.keys().any(|k| k == "type"));' \
   the_page_is_told_the_crosshair_on_macos_only_and_without_permission_why
# SC21 a carried pairing starts the crosshair
it crates/aibd/src/seat_input.rs \
   '            if user_page_takes_none || page.carried {' \
   '            if user_page_takes_none || (page.carried && false) {' \
   a_seat_token_and_a_carried_pairing_never_capture_the_screen
# SC22 a user folder page starts the crosshair
up crates/aibd/src/seat_input.rs \
   '            if user_page_takes_none || page.carried {' \
   '            if (user_page_takes_none && false) || page.carried {'
# SC23 a set area is taken without the person picking (18992 #972 L2)
sy 'pub const SCREENCAPTURE_ARGS: [&str; 4] = ["-i", "-x", "-t", "png"];' \
   'pub const SCREENCAPTURE_ARGS: [&str; 4] = ["-R", "-x", "-t", "png"];' \
   the_crosshair_is_always_asked_and_nothing_skips_it
echo "knives-screen-capture-001c4: SC1–SC23 all bit"
