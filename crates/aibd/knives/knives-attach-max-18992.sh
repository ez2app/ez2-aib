#!/usr/bin/env bash
# aib-knives: os=unix
# AX1–AX25 (attach_limit.rs, seat_input.rs, threads.rs, workspace.rs, media.rs, attach_file.rs,
# ctl.rs; 18992 12-18; DESIGN-attach8-drafts-18992, 9ad07 go 12-18, Andy 「截圖上限開放至8張，也要有
# 一個設定頁」): one text carries at most the page's number of attachments, 8 by default, 1 to 12;
# only the built-in page in this pairing moves it, it is kept in the data folder and listed in the
# version; a seat_input's media and a thread_send's media past it are 400 too_many_attachments
# with max and got; 12 stays the ceiling in every parse; a seat's own pictures stay 4. Each rule, broken,
# turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
al() { python3 -I scripts/knife.py crates/aibd/src/attach_limit.rs "$1" "$2" \
  --expect-fail "attach_limit::tests::$3" \
  -- cargo test -p aibd --locked --lib "attach_limit::tests::$3"; }
pg() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail only_the_built_in_page_moves_the_attachments_number \
  -- cargo test -p aibd --locked --test attach_limit_page only_the_built_in_page_moves_the_attachments_number; }
ce() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail attach_limit::tests::the_number_and_its_body \
  -- cargo test -p aibd --locked --lib attach_limit::tests::the_number_and_its_body; }
si() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" \
  --expect-fail a_seat_puts_its_own_pictures_on_its_post_as_bytes_and_the_page_reads_them \
  -- cargo test -p aibd --locked --test seat_images a_seat_puts_its_own_pictures_on_its_post_as_bytes_and_the_page_reads_them; }
af() { python3 -I scripts/knife.py crates/aibd/src/attach_file.rs "$1" "$2" \
  --expect-fail attach_file::tests::media_takes_ids_and_files_twelve_at_most \
  -- cargo test -p aibd --locked --lib attach_file::tests::media_takes_ids_and_files_twelve_at_most; }
sm() { python3 -I scripts/knife.py crates/aibd/src/media.rs "$1" "$2" \
  --expect-fail a_seat_puts_its_own_pictures_on_its_post_as_bytes_and_the_page_reads_them \
  -- cargo test -p aibd --locked --test seat_images a_seat_puts_its_own_pictures_on_its_post_as_bytes_and_the_page_reads_them; }
mc() { python3 -I scripts/knife.py crates/aibd/src/ctl.rs "$1" "$2" \
  --expect-fail ctl::tests::a_seats_pictures_are_read_here_from_plain_files_by_absolute_path \
  -- cargo test -p aibd --locked --bin aibd ctl::tests::a_seats_pictures_are_read_here_from_plain_files_by_absolute_path; }
# AX1 zero may be set (red on out_of_bounds_taken 0)
al '    (MIN..=CEILING).contains(&n)' '    (MIN - 1..=CEILING).contains(&n)' the_number_and_its_body
# AX2 past the ceiling may be set (red on out_of_bounds_taken 13)
al '    (MIN..=CEILING).contains(&n)' '    (MIN..=CEILING + 1).contains(&n)' the_number_and_its_body
# AX3 the default is not 8 (red on status max 8)
pg crates/aibd/src/attach_limit.rs 'pub const DEFAULT: usize = 8;' 'pub const DEFAULT: usize = 4;'
# AX4 a foreign file is read (red on foreign_file_read)
al '        .filter(|v| v["schema"] == SCHEMA)' \
   '        .filter(|v| v["schema"] == SCHEMA || v["max"].is_u64())' kept_over_a_restart
# AX5 a number past the bounds in the file is read (red on past_ceiling_read)
al '        .filter(|n| in_bounds(*n))' '        .filter(|n| in_bounds(*n) || *n > 0)' kept_over_a_restart
# AX6 a linked file is read (red on link_read)
al '    let ok = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 4096);' \
   '    let ok = std::fs::symlink_metadata(&file).is_ok_and(|m| (m.is_file() || true) && m.len() <= 4096);' \
   a_linked_file_is_neither_read_nor_written_through
# AX7 a large file is read (red on large_file_read)
al '    let ok = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 4096);' \
   '    let ok = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 8192);' \
   kept_over_a_restart
# AX8 written through a link (red on write Err)
al '    if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {' \
   '    if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink() && at == 0) {' \
   a_linked_file_is_neither_read_nor_written_through
# AX9 a set body with another key is taken (red on extra_key_taken)
al '    if o.keys().any(|k| k != "type" && k != "max") {' \
   '    if o.keys().any(|k| k != "type" && k != "max" && k != "bytes") {' the_number_and_its_body
# AX10 a set body past the bounds is parsed (red on out_of_bounds_parsed)
al '    in_bounds(n).then_some(n)' '    (in_bounds(n) || n > 0).then_some(n)' the_number_and_its_body
# AX11 the lists are not added, the longest counts (red on lists_not_added)
al '    let got: usize = vs.iter().map(|v| count(*v)).sum();' \
   '    let got: usize = vs.iter().map(|v| count(*v)).max().unwrap_or(0);' \
   attachments_are_counted_together_against_the_number
# AX12 one past the number is taken (red on past_max_taken)
al '    if got > max {' '    if got > max + 1 {' attachments_are_counted_together_against_the_number
# AX13 a list that is no list counts (red on count of a word)
al '    v.and_then(Value::as_array).map_or(0, Vec::len)' '    v.and_then(Value::as_array).map_or(1, Vec::len)' \
   attachments_are_counted_together_against_the_number
# AX14 the number written is not the one set (red on 12 read as 8)
al '    let body = serde_json::to_vec(&json!({"schema": SCHEMA, "max": max, "by": by, "at": at}))' \
   '    let body = serde_json::to_vec(&json!({"schema": SCHEMA, "max": max.min(DEFAULT), "by": by, "at": at}))' \
   kept_over_a_restart
# AX15 the number held is not the one set (red on status / version 12)
pg crates/aibd/src/attach_limit.rs '    NOW.store(n, Ordering::Relaxed);' '    NOW.store(n.min(DEFAULT), Ordering::Relaxed);'
# AX16 the refusal tells the number, not the count (red on got 9)
pg crates/aibd/src/attach_limit.rs '        Json(json!({"code": TOO_MANY, "max": max, "got": got,' \
   '        Json(json!({"code": TOO_MANY, "max": max, "got": max,'
# AX17 the ceiling is not 12 (red on CEILING 12)
ce crates/aibd/src/media.rs 'pub const ATTACH_MAX: usize = 12;' 'pub const ATTACH_MAX: usize = 13;'
# AX18 a seat_input past the number is not refused (red on nine_taken)
pg crates/aibd/src/seat_input.rs '    if let Some(r) = crate::attach_limit::check(&[body.get("media")]) {' \
   '    if let Some(r) = crate::attach_limit::check(&[body.get("media")]).filter(|_| false) {'
# AX19 a user folder page moves the number (red on user_page_moved_the_number)
pg crates/aibd/src/seat_input.rs $'            if !crate::talk_limit::page_may_move(held_as_user_page(&page).await, page.carried) {\n                return refuse(\n                    StatusCode::FORBIDDEN,\n                    "page_only",\n                    "the attachments\' number is set from the built-in page in this pairing only",' \
   $'            if !crate::talk_limit::page_may_move(held_as_user_page(&page).await && false, page.carried) {\n                return refuse(\n                    StatusCode::FORBIDDEN,\n                    "page_only",\n                    "the attachments\' number is set from the built-in page in this pairing only",'
# AX20 a seat's token reads the number (red on seat_token_moved_the_number)
pg crates/aibd/src/seat_input.rs '                Some(crate::attach_limit::SET | crate::attach_limit::STATUS)' \
   '                Some(crate::attach_limit::SET | crate::attach_limit::STATUS) if body.is_null()'
# AX21 the version lists the default, not the number (red on version 12)
pg crates/aibd/src/workspace.rs '            "attach": crate::attach_limit::status_of(crate::attach_limit::max()),' \
   '            "attach": crate::attach_limit::status_of(crate::attach_limit::DEFAULT.min(crate::attach_limit::max())),'
# AX22 the page's media on a post past the number are not refused (red on page_nine_taken)
si '    if let Some(r) = crate::attach_limit::check(&[body.get("media")]) {' \
   '    if let Some(r) = crate::attach_limit::check(&[body.get("media")]).filter(|_| false) {'
# AX23 a seat's own pictures follow the ceiling, not 4 (red on 5 images taken; 9ad07 12-18: they stay 4)
sm '    if a.is_empty() || a.len() > SEAT_IMAGES_MAX {' \
   '    if a.is_empty() || a.len() > SEAT_IMAGES_MAX.max(ATTACH_MAX) {'
# AX24 the parse takes past the ceiling (red on thirteen taken)
af '    if a.is_empty() || a.len() > ATTACH_MAX {' '    if a.is_empty() || a.len() > ATTACH_MAX + 1 {'
# AX25 the MCP side reads a fifth of a seat's own pictures (red on five_read)
mc '        .filter(|a| (1..=aibd::media::SEAT_IMAGES_MAX).contains(&a.len()))' \
   '        .filter(|a| (1..=aibd::media::SEAT_IMAGES_MAX + 1).contains(&a.len()))'
