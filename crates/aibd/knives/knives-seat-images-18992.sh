#!/usr/bin/env bash
# aib-knives: os=unix
# SG1–SG20 (DESIGN-seat-images r0, afb95 REVIEW-seat-images-r0 M1 M3 N3, 9ad07 12-16; Andy 「AI 自己的截圖也要能點擊可看」): a seat puts its
# own pictures on its thread post as bytes, never as a path aibd opens: PNG / JPEG / WebP only,
# 1 to 4, each at most 8 MB and 9 MB in all, its pixels capped; at most 12 in 10 minutes; a page
# posts with media, a seat names no kept id; the MCP side reads an absolute path, a plain file,
# no link. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
md() { python3 -I scripts/knife.py crates/aibd/src/media.rs "$1" "$2" \
  --expect-fail "media::tests::$3" \
  -- cargo test -p aibd --locked --lib "media::tests::$3"; }
e2e() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" \
  --expect-fail a_seat_puts_its_own_pictures_on_its_post_as_bytes_and_the_page_reads_them \
  -- cargo test -p aibd --locked --test seat_images a_seat_puts_its_own_pictures_on_its_post_as_bytes_and_the_page_reads_them; }
mcp() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail ctl::tests::a_seats_pictures_are_read_here_from_plain_files_by_absolute_path \
  -- cargo test -p aibd --locked --bin aibd ctl::tests::a_seats_pictures_are_read_here_from_plain_files_by_absolute_path; }
# SG1 a GIF taken from a seat (red on not_a_picture gif)
md 'pub const SEAT_KINDS: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];' \
   'pub const SEAT_KINDS: [&str; 3] = ["image/png", "image/jpeg", "image/gif"];' \
   a_seats_images_are_checked_before_anything_is_kept
# SG2 the kind not read (red on svg taken)
md '        if !sniff(&b).is_some_and(|k| SEAT_KINDS.contains(&k)) {' \
   '        if !sniff(&b).is_some_and(|k| SEAT_KINDS.contains(&k)) && b.len() > SEAT_IMAGE_MAX {' \
   a_seats_images_are_checked_before_anything_is_kept
# SG3 a picture over 8 MB taken (red on over)
md '        if b.len() > SEAT_IMAGE_MAX {' \
   '        if b.len() > SEAT_IMAGE_MAX + 1 {' \
   a_seats_images_are_checked_before_anything_is_kept
# SG4 the total not counted (red on total_not_counted)
md '        if total > SEAT_IMAGES_TOTAL_MAX {' \
   '        if total > SEAT_IMAGES_TOTAL_MAX * 2 {' \
   a_seats_images_are_checked_before_anything_is_kept
# SG5 five pictures taken (red on five)
md $'    let a = v.as_array().ok_or("images_invalid")?;\n    if a.is_empty() || a.len() > ATTACH_MAX {' \
   $'    let a = v.as_array().ok_or("images_invalid")?;\n    if a.is_empty() || a.len() > ATTACH_MAX + 1 {' \
   a_seats_images_are_checked_before_anything_is_kept
# SG6 the pixels not capped (red on too_many_pixels)
md '        if too_big(&b) {' \
   '        if too_big(&b) && b.is_empty() {' \
   a_seats_images_are_checked_before_anything_is_kept
# SG7 the rate not kept (red on rate_not_kept)
md '    if q.len() + sizes.len() > SEAT_IMAGES_PER_WINDOW || bytes > SEAT_BYTES_PER_WINDOW {' \
   '    if q.len() + sizes.len() > SEAT_IMAGES_PER_WINDOW * 2 || bytes > SEAT_BYTES_PER_WINDOW {' \
   a_seat_puts_at_most_twelve_pictures_in_ten_minutes
# SG8 a page's images taken (red on page_sent_images)
e2e '    if images.is_some() && (s.is_person() || media.is_some() || s.auto_reply_to.is_some()) {' \
    '    if images.is_some() && (media.is_some() || s.auto_reply_to.is_some()) && s.is_person() {'
# SG9 a seat names a kept id (red on seat_named_an_id)
e2e '    if media.is_some() && !(s.is_person() && !s.safe && s.with_body) {' \
    '    if media.is_some() && !(s.is_person() && !s.safe && s.with_body) && s.is_person() {'
# SG10 the rate not taken on the post (red on rate_not_kept e2e)
e2e '            if !crate::media::seat_rate_take(&s.key, &sizes, std::time::Instant::now()) {' \
    '            if !crate::media::seat_rate_take(&s.key, &sizes, std::time::Instant::now()) && sizes.is_empty() {'
# SG11 a relative path read (red on relative_read)
mcp crates/aibd/src/ctl.rs $'        if !path.is_absolute() {\n            return Err(format!("{p}: an image path is absolute"));' \
    $'        if !path.is_absolute() && p.is_empty() {\n            return Err(format!("{p}: an image path is absolute"));'
# SG12 a link followed (red on link_followed)
mcp crates/aibd/src/media.rs '    let b = read_plain(p).map_err(|e| format!("{}: {e}", p.display()))?;' \
    '    let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;'
# SG13 bytes after a PNG's IEND taken (afb95 r0 M1; red on png_tail)
md '            return i == b.len();' \
   '            return i <= b.len();' \
   a_seats_picture_that_does_not_read_to_its_end_or_moves_is_refused
# SG14 bytes after a JPEG's EOI taken (red on jpeg_tail)
md '    eoi.is_some_and(|at| scan + at + 2 == b.len())' \
   '    eoi.is_some_and(|at| scan + at + 2 <= b.len())' \
   a_seats_picture_that_does_not_read_to_its_end_or_moves_is_refused
# SG15 a WebP whose RIFF length is not its file's taken (red on riff_length)
md '            let Some(chunks) = webp_chunks(b).filter(|_| whole) else {' \
   '            let Some(chunks) = webp_chunks(b).filter(|_| whole || !whole) else {' \
   a_seats_picture_that_does_not_read_to_its_end_or_moves_is_refused
# SG16 an animated WebP taken (red on anim_chunks)
md '            if animated {' \
   '            if animated && b.is_empty() {' \
   a_seats_picture_that_does_not_read_to_its_end_or_moves_is_refused
# SG17 a seat's picture not read to its end at all: the third of three taken (red on third_png_tail)
md '        seat_clean(&b)?;' \
   '        let _ = seat_clean(&b);' \
   a_seats_picture_that_does_not_read_to_its_end_or_moves_is_refused
# SG18 the same post sent again (its idem_key) with pictures is not answered before any picture is kept (afb95 r0 N7; red on resend)
e2e '            Some(Some(r)) if r.thread_id == t.thread_id && r.body_sha256 == sha => {' \
    '            Some(Some(r)) if r.thread_id == t.thread_id && r.body_sha256 == sha && body.get("images").is_none() => {'
# SG19 four pictures at the most and the longest words do not fit one act (afb95 r0 N3; red on full_post_refused)
# (on the post: the media tests size their pictures from this constant, so only a post that has to fit
# ACT_BODY_MAX can tell; 12 MiB in base64 is 16 MiB, over it)
python3 -I scripts/knife.py crates/aibd/src/media.rs 'pub const SEAT_IMAGES_TOTAL_MAX: usize = 9 * 1024 * 1024;' \
  'pub const SEAT_IMAGES_TOTAL_MAX: usize = 12 * 1024 * 1024;' \
  --expect-fail a_seat_puts_its_own_pictures_on_its_post_as_bytes_and_the_page_reads_them \
  -- cargo test -p aibd --locked --test seat_images a_seat_puts_its_own_pictures_on_its_post_as_bytes_and_the_page_reads_them
# SG20 the bytes of a seat's pictures not counted (afb95 r0 N2; red on bytes_not_kept)
md '    if q.len() + sizes.len() > SEAT_IMAGES_PER_WINDOW || bytes > SEAT_BYTES_PER_WINDOW {' \
   '    if q.len() + sizes.len() > SEAT_IMAGES_PER_WINDOW || bytes > SEAT_BYTES_PER_WINDOW * 2 {' \
   a_seat_puts_at_most_twelve_pictures_in_ten_minutes
