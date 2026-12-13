#!/usr/bin/env bash
# aib-knives: os=unix   # web_custom_screen uses the seat-input harness (cfg(unix)); the lib tests run anywhere
# CA1–CA19 (12-11, DECISION-custom-screen-5b560-1211 + 12:3x; IFACE-custom-screen-web-acts-39ac5-1211): the
# aibd half of 自訂畫面 甲. The style's acts only add (a kept style is never overwritten, a number never used
# twice, nothing removed), take user.css only and never through a link, refuse @font-face; only the built-in
# page in this pairing uses them; the whole page (S107) is off and a style alone never makes web_source user;
# 「看改好的」's preview token reads and sends web_state only, its code works once, it ends with its pairing,
# never in a URL. Each, broken, turns its own test red on its own reason. CS3–CS6 / CSF1–CSF2 of the
# DECISION are the ones named below; CS1 / CS2 and the page's halves are knives-custom-screen-page.sh.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail the_style_is_the_built_in_pages_and_served_only_as_a_style \
  -- cargo test -p aibd --locked --test web_custom_screen the_style_is_the_built_in_pages_and_served_only_as_a_style; }
# CA1 (CS4) a number is used again: two in one minute take one name (red on name_taken_twice: the second write is refused by create_new)
kl crates/aibd/src/web_custom.rs "        + 1" "        + 0" web_custom::tests::two_in_one_minute_do_not_take_one_name
# CA2 (CS3) the style in use is not kept before it is replaced (red on lost)
kl crates/aibd/src/web_custom.rs '    keep(d, "v", &b, now).map(|_| ())' '    keep(d, "v", &b[..0], now).map(|_| ())' web_custom::tests::apply_keeps_the_old_and_the_new_and_removes_nothing
# CA3a (CS5, afb95 CA3 L1) the style's name is opened through a link (red on link_read)
kl crates/aibd/src/web_custom.rs '        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)' '        .custom_flags(nix::libc::O_NONBLOCK)' web_custom::tests::only_the_style_file_is_taken_and_never_through_a_link
# CA3b (afb95 CA3 L1) what was opened is read whatever it is: a fifo reads as an empty style (red on fifo_read)
kl crates/aibd/src/web_custom.rs '    m.is_file()' '    m.is_file() || true' web_custom::tests::only_the_style_file_is_taken_and_never_through_a_link
# CA4 (CSF1, aibd half) a style with @font-face is served (red on served)
kl crates/aibd/src/web_custom.rs '    !(plain.contains("@import") || plain.contains("@font-face") || at_name_escaped(&plain))' '    !(plain.contains("@import") || at_name_escaped(&plain))' web_custom::tests::a_style_with_a_font_or_an_import_is_not_served
# CA4b (afb95 r4 L2) the at-rule's name is read in its own case: @IMPORT / @Font-Face are served (red on served)
kl crates/aibd/src/web_custom.rs '    let plain = text.to_ascii_lowercase();' '    let plain = text.to_string();' web_custom::tests::a_style_with_a_font_or_an_import_is_not_served
# CA4c (afb95 r4 L2) a backslash inside an at-rule's name is let by: @i\6dport is served (red on served)
kl crates/aibd/src/web_custom.rs '            .any(|c| c == '"'"'\\'"'"')' '            .any(|c| c == '"'"'\\'"'"' && plain.is_empty())' web_custom::tests::a_style_with_a_font_or_an_import_is_not_served
# CA5 a carried pairing uses the style's acts (red on carried_taken)
kl crates/aibd/src/web_custom.rs '    user_page || carried' '    user_page || (carried && false)' web_custom::tests::a_user_page_or_a_carried_pairing_is_refused
# CA6 (CS6) a style alone makes web_source user (red on style_made_user_page)
kt crates/aibd/src/static_files.rs '        .is_some_and(|d| user_file(d, "index.html").is_some());' '        .is_some_and(|d| user_file(d, "index.html").is_some() || user_file(d, "user.css").is_some());'
# CA7 (CSF2) web/ gives another file than user.css: the whole page is served (red on whole_page_served)
kt crates/aibd/src/static_files.rs '        .filter(|_| WHOLE_PAGE && !shadows_builtin(ASSETS, &path))' '        .filter(|_| (WHOLE_PAGE || true) && !shadows_builtin(ASSETS, &path))'
# CA8 「看改好的」 is sent the style in use, not the draft (red on draft_not_served)
kt crates/aibd/src/static_files.rs '        "/user-draft.css" => data.join("web-draft"),' '        "/user-draft.css" => data.join("web"),'
# CA9 a preview token sends an act other than web_state (red on preview_wrote)
kt crates/aibd/src/seat_input.rs '    if page.preview && kind.as_deref() != Some(crate::web_custom::STATE) {' '    if false && page.preview && kind.as_deref() != Some(crate::web_custom::STATE) {'
# CA10 a preview token reaches a write route (red on preview_reaches)
kl crates/aibd/src/guard.rs '    read || (path == ACT && *method == Method::POST)' '    read || path == ACT || *method == Method::POST' guard::tests::a_preview_does_not_read_what_writes
# CA11 a preview token reads a GET that changes something (red on preview_reads)
kl crates/aibd/src/guard.rs 'const PREVIEW_NOT_READ: &[&str] = &[PREVIEW, SEAT_TREE_LOG, SEAT_TREE_DIFF];' 'const PREVIEW_NOT_READ: &[&str] = &[SEAT_TREE_LOG, SEAT_TREE_DIFF];' guard::tests::a_preview_does_not_read_what_writes
# CA12 a preview code works twice (red on code_taken_twice)
kl crates/aibd/src/web_preview.rs '        let e = self.codes.remove(i?);' '        let e = self.codes[i?].clone();' web_preview::tests::a_code_gives_one_token_once
# CA13 a preview token outlives the pairing that opened it (red on preview_outlives_pairing)
kt crates/aibd/src/guard.rs '        if !cfg.pairing.confirmed_digest(parent) {' '        if !(cfg.pairing.confirmed_digest(parent) || true) {'
# CA14 a preview token in a URL is taken (red on token_in_url_taken)
kt crates/aibd/src/guard.rs '        || preview_in_url(raw_path, req.uri().query())' '        || (false && preview_in_url(raw_path, req.uri().query()))'
# CA15 (39ac5 current_aib) a style put back has no build named: the page cannot say AIB changed under it (red on put_back_without_its_build)
kl crates/aibd/src/web_custom.rs '    (b.len() <= 200).then(|| String::from_utf8_lossy(&b).into_owned())' '    (b.len() <= 200 && b.is_empty()).then(|| String::from_utf8_lossy(&b).into_owned())' web_custom::tests::back_to_built_in_moves_the_style_aside_and_back_again
# CA16 (aeb5c 9b426ed7ad M1 b) a style that is not UTF-8 is read as if it were: UTF-16 with its mark is served (red on utf16le_served)
kl crates/aibd/src/web_custom.rs '    let Ok(text) = std::str::from_utf8(css) else {' '    let Ok(text) = std::str::from_utf8(css).or(Ok::<_, ()>("")) else {' web_custom::tests::a_utf16le_style_is_not_served
# CA17 (aeb5c M1 b) a NUL is let by: UTF-16 with no mark is served (red on utf16_no_bom_served)
kl crates/aibd/src/web_custom.rs "    if text.contains('\\0') {" "    if text.contains('\\0') && false {" web_custom::tests::a_utf16be_style_is_not_served
# CA18 (aeb5c M2) the temporary name is fixed: a link the AI put there blocks every write (red on link_blocked)
kl crates/aibd/src/web_custom.rs '    let tmp = dir.join(format!(".{name}.{rnd}.new"));' '    let tmp = dir.join(format!(".{name}.new{}", &rnd[..0]));' web_custom::tests::a_link_at_a_temporary_name_is_not_written_through
# CA19 (aeb5c M2) the temporary file may be one already there and is opened through a link (red on opened_through_link)
kl crates/aibd/src/web_custom.rs '        .custom_flags(nix::libc::O_NOFOLLOW)' '        .custom_flags(0).create_new(false).create(true).truncate(true)' web_custom::tests::a_new_file_is_never_opened_through_a_link
