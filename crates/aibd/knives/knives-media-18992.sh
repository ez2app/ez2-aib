#!/usr/bin/env bash
# aib-knives: os=unix
# MD1–MD39 (5b560 12-08, Andy 截圖貼上; aeb5c RECEIPT-paste-image-repro-aeb5c-1208): media_put
# keeps a picture (PNG / JPEG / WebP / GIF by its bytes, at most 12 MB, aibd's names only), and
# seat_input / thread_send with media copy it into the called seat's own folder, never through a
# link, and type its path under the words. Run from the repo root; -eo pipefail like GitHub's
# `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
un() { python3 -I scripts/knife.py crates/aibd/src/media.rs "$1" "$2" \
  --expect-fail "media::tests::$3" \
  -- cargo test -p aibd --locked --lib "media::tests::$3"; }
mp() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail "$4" \
  -- cargo test -p aibd --locked --test media_put "$4"; }
ca() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_seat_token_and_a_carried_pairing_keep_and_hand_no_picture \
  -- cargo test -p aibd --locked --test media_carried a_seat_token_and_a_carried_pairing_keep_and_hand_no_picture; }
up() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_user_folder_page_keeps_and_hands_no_picture \
  -- cargo test -p aibd --locked --test media_userpage a_user_folder_page_keeps_and_hands_no_picture; }
# MD1 a PNG is told by fewer than its eight bytes
un '    if b.starts_with(b"\x89PNG\r\n\x1a\n") {' \
   '    if b.starts_with(b"\x89PNG") {' \
   a_picture_is_told_by_its_first_bytes
# MD2 a WebP shorter than its header is read past its end
un '    } else if b.len() >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {' \
   '    } else if b.len() >= 11 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {' \
   a_picture_is_told_by_its_first_bytes
# MD3 any RIFF is a WebP
un '    } else if b.len() >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {' \
   '    } else if b.len() >= 12 && b.starts_with(b"RIFF") && (&b[8..12] == b"WEBP" || true) {' \
   a_picture_is_told_by_its_first_bytes
# MD4 a GIF87a is not a picture
un '    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {' \
   '    } else if b.starts_with(b"GIF89a") {' \
   a_picture_is_told_by_its_first_bytes
# MD5 upper case hex is a name
un '                .all(|b| b.is_ascii_digit() || (b'"'"'a'"'"'..=b'"'"'f'"'"').contains(&b))' \
   '                .all(|b| b.is_ascii_hexdigit())' \
   a_picture_name_is_md_and_sixteen_lowercase_hex
# MD6 a longer name is a name
un '        h.len() == 16' \
   '        h.len() >= 16' \
   a_picture_name_is_md_and_sixteen_lowercase_hex
# MD7 a mime that says another kind is taken
un '    if mime.is_some_and(|m| m != kind) {' \
   '    if mime.is_some_and(|m| m != kind) && false {' \
   a_picture_is_kept_under_aibds_name_and_only_the_four_kinds
# MD8 one byte past 12 MB is kept
un '    if bytes.len() > PUT_MAX {' \
   '    if bytes.len() > PUT_MAX + 1 {' \
   a_picture_is_kept_under_aibds_name_and_only_the_four_kinds
# MD9 a picture is read through a link
un '            .custom_flags(nix::libc::O_NOFOLLOW)' \
   '            .custom_flags(0)' \
   a_picture_is_found_by_its_own_name_and_kind_only
# MD10 a kept picture is readable by others
un '        o.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);' \
   '        o.mode(0o644).custom_flags(nix::libc::O_NOFOLLOW);' \
   a_picture_is_kept_under_aibds_name_and_only_the_four_kinds
# MD11 a file under a picture's name is read whatever its kind
un '        (sniff(&b) == Some(*mime)).then_some((file, b))' \
   '        (sniff(&b).is_some() || mime.is_empty()).then_some((file, b))' \
   a_picture_is_found_by_its_own_name_and_kind_only
# MD12 a file past 12 MB is read
un '    if b.len() > PUT_MAX {' \
   '    if b.len() > PUT_MAX + 1 {' \
   a_picture_is_found_by_its_own_name_and_kind_only
# MD13 one picture more than the count is kept
un '        if n < count && total + len <= bytes {' \
   '        if n <= count && total + len <= bytes {' \
   past_the_limits_the_oldest_go_and_the_new_one_stays
# MD14 more bytes than the limit are kept
un '        if n < count && total + len <= bytes {' \
   '        if n < count && total + len <= bytes + 10 {' \
   past_the_limits_the_oldest_go_and_the_new_one_stays
# MD15 the picture just kept may go
un '        if name == keep {' \
   '        if name == keep && false {' \
   past_the_limits_the_oldest_go_and_the_new_one_stays
# MD16 the picture just kept is not counted
un '        n = 1;' \
   '        n = 0;' \
   past_the_limits_the_oldest_go_and_the_new_one_stays
# MD17 five pictures go with one text
un $'    let a = v.as_array().ok_or("media")?;\n    if a.is_empty() || a.len() > ATTACH_MAX {' \
   $'    let a = v.as_array().ok_or("media")?;\n    if a.is_empty() || a.len() > ATTACH_MAX + 1 {' \
   media_is_one_to_four_of_aibds_names
# MD18 an empty media list is taken
un $'    let a = v.as_array().ok_or("media")?;\n    if a.is_empty() || a.len() > ATTACH_MAX {' \
   $'    let a = v.as_array().ok_or("media")?;\n    if a.len() > ATTACH_MAX {' \
   media_is_one_to_four_of_aibds_names
# MD19 a seat folder that is a link is written through
un '            .custom_flags(nix::libc::O_DIRECTORY | nix::libc::O_NOFOLLOW)' \
   '            .custom_flags(nix::libc::O_DIRECTORY)' \
   pictures_are_copied_into_the_seats_folder_never_through_a_link
# MD20 a 附圖 that is a link is written through
un '            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,' \
   '            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_CLOEXEC,' \
   pictures_are_copied_into_the_seats_folder_never_through_a_link
# MD21 git is not kept out of 附圖
un '    match into.write_new(".gitignore", IGNORE_ALL.as_bytes()) {' \
   '    match into.write_new(".gitignore", &IGNORE_ALL.as_bytes()[..0]) {' \
   pictures_are_copied_into_the_seats_folder_never_through_a_link
# MD22 another file under the picture's name passes as the picture
un '                if into.read(&file).ok().as_deref() != Some(&b[..]) {' \
   '                if into.read(&file).ok().as_deref() != Some(&b[..]) && false {' \
   pictures_are_copied_into_the_seats_folder_never_through_a_link
# MD23 a missing picture is left out and the rest copied
un '        got.push(find(media, id).ok_or("not_found")?);' \
   '        got.extend(find(media, id));' \
   pictures_are_copied_into_the_seats_folder_never_through_a_link
# MD24 the paths are not set apart from the words
un '    t.push_str("\n\n[附圖]");' \
   '    t.push_str("\n[附圖]");' \
   the_paths_go_one_a_line_under_the_words
# MD25 the page is not told media_put is there (its ctHas stays false)
mp crates/aibd/src/seat_input.rs \
   '    crate::media::PUT,' \
   '    crate::seat_move::UNMOVE,' \
   a_pasted_picture_is_kept_and_handed_to_the_seat_with_its_path
# MD26 the act route keeps axum's 2 MB (a screenshot past it never arrives)
mp crates/aibd/src/api.rs \
   '                crate::media::ACT_BODY_MAX,' \
   '                2 * 1024 * 1024,' \
   the_act_route_takes_a_picture_up_to_twelve_mb_of_the_four_kinds_only
# MD27 the seat is not typed the paths
mp crates/aibd/src/seat_input.rs \
   '                Ok(handed) => crate::media::with_attachments(text, &handed),' \
   '                Ok(handed) => crate::media::with_attachments(text, &crate::media::Attached { texts: handed.texts, pictures: vec![] }),' \
   a_pasted_picture_is_kept_and_handed_to_the_seat_with_its_path
# MD28 a called seat in a thread is not typed its paths
mp crates/aibd/src/threads.rs \
   '                    let words = crate::media::with_pictures(text, &paths);' \
   '                    let words = crate::media::with_pictures(text, &paths[..0]);' \
   a_thread_post_hands_the_pictures_to_each_called_seat_only
# MD29 the post does not keep the ids for the page
mp crates/aibd/src/threads.rs \
   '        if let Some(ids) = p.item.get("media") {' \
   '        if let Some(ids) = p.item.get("media_not_kept") {' \
   a_thread_post_hands_the_pictures_to_each_called_seat_only
# MD30 a user folder page keeps a picture
up crates/aibd/src/seat_input.rs \
   '            let user_page_keeps_none = held_as_user_page(&page).await;' \
   '            let user_page_keeps_none = held_as_user_page(&page).await && false;'
# MD31 a user folder page hands a picture to a seat
up crates/aibd/src/seat_input.rs \
   '        let user_page_hands_none = page.carried || held_as_user_page(&page).await;' \
   '        let user_page_hands_none = page.carried || (held_as_user_page(&page).await && false);'
# MD32 a user folder page posts a picture in a thread
up crates/aibd/src/threads.rs \
   '    if media.is_some() && !(s.is_person() && !s.safe && s.with_body) {' \
   '    if media.is_some() && !(s.is_person() && !s.safe && s.with_body) && false {'
# MD33 a file already under the picture's name in 附圖 is written over
un '                | OFlag::O_EXCL' \
   '                | OFlag::O_TRUNC' \
   pictures_are_copied_into_the_seats_folder_never_through_a_link
# MD34–MD37 (afb95 REVIEW-pr965 L2): a carried pairing and a seat's own token
# MD34 a carried pairing keeps a picture
ca crates/aibd/src/seat_input.rs \
   '            if user_page_keeps_none || page.carried {' \
   '            if user_page_keeps_none {'
# MD35 a carried pairing hands a picture to a seat
ca crates/aibd/src/seat_input.rs \
   '        let user_page_hands_none = page.carried || held_as_user_page(&page).await;' \
   '        let user_page_hands_none = held_as_user_page(&page).await;'
# MD36 a carried pairing posts a picture in a thread
ca crates/aibd/src/threads.rs \
   '    if media.is_some() && !(s.is_person() && !s.safe && s.with_body) {' \
   '    if media.is_some() && !(s.is_person() && s.with_body) {'
# MD37 a seat's own token posts a picture in a thread
ca crates/aibd/src/threads.rs \
   '    if media.is_some() && !(s.is_person() && !s.safe && s.with_body) {' \
   '    if media.is_some() && !(!s.safe && s.with_body) {'
# MD38 a seat's text to a seat names pictures and goes without them (afb95 REVIEW-pr965 L2)
ca crates/aibd/src/seat_send.rs \
   '    if body.get("media").is_some() {' \
   '    if body.get("media").is_some() && false {'
# MD39 a picture is created by its path in 附圖, not under 附圖's handle (aeb5c REVIEW-pr965 M1);
# against the one swap made after 附圖 was opened, so it bites every time. The 1000-round swap
# test (a_seat_swapping_its_folder_for_a_link_never_gets_a_picture_written_through) is a race:
# against it this knife bit 4 of 5 runs on macOS (300 rounds 2/2, 1000 rounds 2/3), so it is not a knife's test
un '            let fd = nix::fcntl::openat(&self.fd, name, create, Mode::S_IRUSR | Mode::S_IWUSR)?;' \
   '            let fd = nix::fcntl::open(&self.dir.join(name), create, Mode::S_IRUSR | Mode::S_IWUSR)?;' \
   a_folder_swapped_for_a_link_after_it_was_opened_is_not_written_through
