#!/usr/bin/env bash
# aib-knives: os=unix
# TP1–TP18 (B42; the B42 design r0 LP1–LP10, afb95 on the B42 design
# M1 L1 L3; 5b560 12-08 r5): text_put keeps a long text the person pasted (1 byte to 2 MiB, no
# NUL, aibd's name), and seat_input with its id copies it into the seat's own 附件/, never through
# a link, and types the seat its length, SHA-256 and path, never a word of it. Run from the repo
# root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
un() { python3 -I scripts/knife.py crates/aibd/src/media.rs "$1" "$2" \
  --expect-fail "media::tests::$3" \
  -- cargo test -p aibd --locked --lib "media::tests::$3"; }
tp() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail "$4" \
  -- cargo test -p aibd --locked --test text_put "$4"; }
# TP1 (LP1) one byte past 2 MiB is kept
un '    } else if t.len() > TEXT_MAX {' \
   '    } else if t.len() > TEXT_MAX + 1 {' \
   a_long_text_is_kept_whole_under_aibds_name_up_to_two_mib_without_nul
# TP2 (LP2) a NUL is kept
un "    } else if t.contains('\\0') {" \
   "    } else if t.contains('\\0') && false {" \
   a_long_text_is_kept_whole_under_aibds_name_up_to_two_mib_without_nul
# TP3 (LP3) the kept file's name carries the text's first line
un $'    let file = format!("{id}.{TEXT_EXT}");\n    write_new(dir, &file, text.as_bytes())' \
   $'    let file = format!("{id}.{}.{TEXT_EXT}", text.lines().next().unwrap_or(""));\n    write_new(dir, &file, text.as_bytes())' \
   a_long_text_is_kept_whole_under_aibds_name_up_to_two_mib_without_nul
# TP4 a kept long text is readable by others
un '        o.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);' \
   '        o.mode(0o644).custom_flags(nix::libc::O_NOFOLLOW);' \
   a_long_text_is_kept_whole_under_aibds_name_up_to_two_mib_without_nul
# TP5 a kept file that has come to hold a NUL is handed on
un '    text_refused(&words).is_none().then_some((file, words))' \
   '    (text_refused(&words).is_none() || !words.is_empty()).then_some((file, words))' \
   a_long_text_is_kept_whole_under_aibds_name_up_to_two_mib_without_nul
# TP6 the long texts are not counted against the limits
un '            if !id_ok(id) || (ext_of_ext(ext).is_none() && ext != TEXT_EXT) || held.contains(id) {' \
   '            if !id_ok(id) || ext_of_ext(ext).is_none() || held.contains(id) {' \
   long_texts_go_with_the_pictures_past_the_limits
# TP7 (LP4) a long text goes to 附圖
un '    let into = AttachDir::open(seat_dir, TEXT_DIR).map_err(|_| "seat_folder")?;' \
   '    let into = AttachDir::open(seat_dir, ATTACH_DIR).map_err(|_| "seat_folder")?;' \
   a_long_text_goes_to_the_seats_attachments_and_a_picture_to_its_pictures
# TP8 (LP8) another file under the text's name in 附件 passes as the text
un '                && into.read(&file).ok().as_deref() == Some(b);' \
   '                && (into.read(&file).ok().as_deref() == Some(b) || b.is_empty() || true);' \
   a_long_text_goes_to_the_seats_attachments_and_a_picture_to_its_pictures
# TP9 git is not kept out of 附件
un '    if let Err(e) = into.write_new(".gitignore", IGNORE_ALL.as_bytes()) {' \
   '    if let Err(e) = into.write_new(".gitignore", &IGNORE_ALL.as_bytes()[..0]) {' \
   a_long_text_goes_to_the_seats_attachments_and_a_picture_to_its_pictures
# TP10 (LP5) the seat is not told the path
un '            x.path.display()' \
   '            x.path.display().to_string().len()' \
   a_seat_is_told_a_long_texts_length_sha_and_path_never_its_words
# TP11 (LP5) the seat is not told the SHA-256
un '            x.sha16,' \
   '            &x.sha16[..0],' \
   a_seat_is_told_a_long_texts_length_sha_and_path_never_its_words
# TP12 the page is not told text_put is there (its ctHas stays false)
tp crates/aibd/src/seat_input.rs \
   '    crate::media::TEXT_PUT,' \
   '    crate::media::PUT,' \
   a_pasted_long_text_is_kept_and_handed_to_the_seat_as_a_file
# TP13 seat_input types the pictures only (the long text's line is lost)
tp crates/aibd/src/seat_input.rs \
   '                Ok(handed) => crate::media::with_attachments(text, &handed),' \
   '                Ok(handed) => crate::media::with_pictures(text, &handed.pictures),' \
   a_pasted_long_text_is_kept_and_handed_to_the_seat_as_a_file
# TP14 (L1) the act route keeps 2 MiB and a little: a long text JSON writes six-fold never arrives
tp crates/aibd/src/api.rs \
   '                crate::media::ACT_BODY_MAX,' \
   '                crate::media::TEXT_MAX + 64 * 1024,' \
   the_act_route_keeps_a_long_text_up_to_two_mib_without_nul_and_says_none_of_it
# TP15 (L3) a refusal says the text
tp crates/aibd/src/media.rs \
   '                "a long text has no NUL character; nothing was kept",' \
   '                &text.replace('"'"'\0'"'"', ""),' \
   the_act_route_keeps_a_long_text_up_to_two_mib_without_nul_and_says_none_of_it
# TP16 (LP10 / the B42 design r0 Q2) a thread post hands a long text on
tp crates/aibd/src/threads.rs \
   '            match crate::media::attach_to(&st, &seat, ids).await {' \
   '            match crate::media::attach_all_to(&st, &seat, ids).await.map(|a| a.pictures) {' \
   a_long_text_goes_to_one_seat_never_through_a_link_nor_to_a_thread
# TP17 (LP7) a 附件 that is a link is written through
tp crates/aibd/src/media.rs \
   '            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,' \
   '            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_CLOEXEC,' \
   a_long_text_goes_to_one_seat_never_through_a_link_nor_to_a_thread
# TP18 (LP6 / afb95 M1) a user folder page keeps a long text (its own test binary: the web
# source a user folder sets is the whole process's)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            let user_page_keeps_none = held_as_user_page(&page).await;' \
  '            let user_page_keeps_none = held_as_user_page(&page).await && false;' \
  --expect-fail a_user_folder_page_keeps_and_hands_no_long_text \
  -- cargo test -p aibd --locked --test text_put_userpage a_user_folder_page_keeps_and_hands_no_long_text
