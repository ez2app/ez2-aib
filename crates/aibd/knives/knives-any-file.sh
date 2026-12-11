#!/usr/bin/env bash
# aib-knives: os=unix
# AF1–AF16: any file pasted or dropped in the chat reaches the seat as a path, never as its bytes.
# Only the person's own page uploads; a length is a must; never more bytes; a move never replaces a
# file and never moves one with a second name or keeps it runnable; the name carries no line break or
# direction mark; a host or site seat takes no file; a file changed after it was taken is refused.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
u() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aibd --locked --lib "$4"; }
# AF1 a page of a user's folder uploads (red on user_page_keeps_a_file)
python3 -I scripts/knife.py crates/aibd/src/attach_file.rs '    if page.carried || crate::seat_input::held_as_user_page(&page).await {' '    if page.carried {' \
  --expect-fail a_user_folder_page_keeps_no_file -- cargo test -p aibd --locked --test attach_file_userpage a_user_folder_page_keeps_no_file
# AF2 no length is taken (red on no_length_taken)
u crates/aibd/src/attach_file.rs '        return Err((StatusCode::LENGTH_REQUIRED, "length_required"));' '        return Ok(0);' \
  attach_file::tests::a_length_is_a_must_and_chunked_is_refused
# AF3 more bytes than the length are kept (red on more_bytes_taken)
u crates/aibd/src/attach_file.rs '                if got > len {' '                if got > len + 1_000_000 {' \
  attach_file::tests::a_file_is_taken_whole_and_more_bytes_are_refused
# AF4 a move replaces a file of the same name (red on replaced)
if [ "$(uname -s)" = Darwin ]; then
  python3 -I scripts/knife.py crates/aib-sys/src/attachfile.rs '            libc::RENAME_EXCL,' '            0,' \
    --expect-fail attachfile::tests::a_move_never_replaces_a_file_already_there -- cargo test -p aib-sys --locked --lib attachfile::tests::a_move_never_replaces_a_file_already_there
else
  python3 -I scripts/knife.py crates/aib-sys/src/attachfile.rs '            libc::RENAME_NOREPLACE,' '            0,' \
    --expect-fail attachfile::tests::a_move_never_replaces_a_file_already_there -- cargo test -p aib-sys --locked --lib attachfile::tests::a_move_never_replaces_a_file_already_there
fi
# AF5 a file with a second name is moved (red on linked_file_moved)
u crates/aibd/src/media.rs '            m.nlink() == 1' '            m.nlink() >= 1' \
  attach_file::tests::a_file_with_a_second_name_is_not_moved
# AF6 a moved file stays runnable (red on runnable_kept)
u crates/aibd/src/media.rs '            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;' '            f.set_permissions(std::fs::Permissions::from_mode(0o700))?;' \
  attach_file::tests::a_file_moves_in_never_over_one_and_never_runnable
# AF7 a line break in a name reaches the seat (red on name_line_broken)
u crates/aibd/src/attach_file.rs '    c.is_control()' '    false' \
  attach_file::tests::a_line_break_or_direction_mark_never_reaches_the_seat
# AF8 a direction mark in a name reaches the seat (red on direction_kept)
u crates/aibd/src/attach_file.rs " | '\\u{202a}'..='\\u{202e}' | " ' | ' \
  attach_file::tests::a_line_break_or_direction_mark_never_reaches_the_seat
# AF9 a host seat is given a file (red on file_for_a_host_seat)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs '            if !crate::attach_file::mode_takes_files(mode.as_deref()) {' '            if !crate::attach_file::mode_takes_files(mode.as_deref()) && mode.is_none() {' \
  --expect-fail a_dropped_file_reaches_the_seat_as_a_path_and_a_host_seat_takes_none -- cargo test -p aibd --locked --test attach_file a_dropped_file_reaches_the_seat_as_a_path_and_a_host_seat_takes_none
# AF9b any mode takes files (red on files_for_host_or_site)
u crates/aibd/src/attach_file.rs '    matches!(mode, Some("safe" | "work" | "dgrs"))' '    mode.is_some()' \
  attach_file::tests::a_host_or_site_seat_takes_no_file
# AF10 a file changed after it was taken is attached (red on changed_file_attached)
u crates/aibd/src/attach_file.rs '? != x.sha256 {' '?.is_empty() {' \
  attach_file::tests::a_file_changed_after_it_was_taken_is_not_attached
# AF11 the path line carries a name past 80 characters (afb95 REVIEW-any-file L1; red on long_name_told)
u crates/aibd/src/attach_file.rs 'let cut = fit_chars(&fit(&s, NAME_MAX), SHOWN_MAX);' 'let cut = fit_chars(&fit(&s, NAME_MAX), NAME_MAX);' \
  attach_file::tests::a_long_name_never_reaches_the_seat_past_eighty_characters
# AF12 a file just moved in is not known yet when the other upload prunes (afb95 L2; red on kept_file_pruned)
# (afb95 REVIEW 9660667ec9 N2: this knife drops the insert; it cannot catch the insert moved after the rename, since the
#  test's hook runs once both are done. The order is the comment on that line in keep_in.)
u crates/aibd/src/attach_file.rs '    kept_lock().insert(id.to_owned(), k); // known first, then a file (L2)' '    drop(k);' \
  attach_file::tests::a_file_just_kept_is_never_taken_for_one_aibd_does_not_know
# AF13 a file on its way into a seat is not marked in hand (aeb5c REVIEW-any-file L2; red on handed_file_pruned)
u crates/aibd/src/attach_file.rs '                x.handing = true; // in hand: a prune leaves it (aeb5c L2)' '                let _ = &x;' \
  attach_file::tests::a_file_in_hand_is_never_pruned_on_its_way_into_a_seat
# AF14 a file given back is not marked in hand before it is back (aeb5c L2; red on given_back_file_pruned)
u crates/aibd/src/attach_file.rs '        x.handing = true; // in hand before it is back (aeb5c L2)' '        x.handing = false;' \
  attach_file::tests::a_file_given_back_is_never_pruned_before_it_is_kept_again
# AF15 a prune takes a file in hand (aeb5c L2; red on handed_file_pruned)
u crates/aibd/src/attach_file.rs '            Some(x) if x.handing => continue,' '            Some(x) if x.handing && false => continue,' \
  attach_file::tests::a_file_in_hand_is_never_pruned_on_its_way_into_a_seat
# AF16 a cut name ends on a dot or a space, which Windows drops (afb95 REVIEW 9660667ec9 N1; red on name_end_eaten)
u crates/aibd/src/attach_file.rs "    let cut = cut.trim_end_matches(|c: char| c == '.' || c.is_whitespace());" '    let cut = cut.as_str();' \
  attach_file::tests::a_cut_name_never_ends_on_a_dot_or_a_space
