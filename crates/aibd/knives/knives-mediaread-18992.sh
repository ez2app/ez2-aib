#!/usr/bin/env bash
# aib-knives: os=unix
# MR1–MR25 (MR21–MR25 afb95 REVIEW-rv1216 N1a–N1d; afb95 TABLE-chat-access-afb95-1216 §5; 9ad07 12-16 condition E): GET
# /api/v1/media/{id} gives a picture on a post to the built-in page and a carried pairing's page
# only, with nosniff, default-src 'none' and private, no-store; a picture's place and camera are
# taken out (a GIF's XMP and comment too, its loop count kept); one too many pixels is refused; a picture on a post, or kept within the hour, is
# never pruned. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
un() { python3 -I scripts/knife.py crates/aibd/src/media.rs "$1" "$2" \
  --expect-fail "media::tests::$3" \
  -- cargo test -p aibd --locked --lib "media::tests::$3"; }
rd() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_picture_on_a_post_is_read_back_by_the_page_only \
  -- cargo test -p aibd --locked --test media_read a_picture_on_a_post_is_read_back_by_the_page_only; }
M=crates/aibd/src/media.rs
# MR1 the answer lacks nosniff (red on no_nosniff)
rd crates/aibd/src/media.rs '            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),' \
        '            (header::VARY, "nosniff"),'
# MR2 the answer lacks default-src 'none' (red on no_csp)
rd crates/aibd/src/media.rs '            (header::CONTENT_SECURITY_POLICY, READ_CSP),' \
        '            (header::VARY, READ_CSP),'
# MR3 the answer may be kept by a shared cache (red on kept_in_cache)
rd crates/aibd/src/media.rs '            (header::CACHE_CONTROL, READ_CACHE),' \
        '            (header::VARY, READ_CACHE),'
# MR4 a user folder page reads pictures (red on user_page_reads)
rd crates/aibd/src/media.rs '    if page.preview || crate::seat_input::held_as_user_page(&page).await {' \
        '    if page.preview || (crate::seat_input::held_as_user_page(&page).await && false) {'
# MR5 a picture on no post is read (red on loose_read)
rd crates/aibd/src/media.rs '    if on_post.is_none() {' \
        '    if on_post.is_none() && false {'
# MR6 the post lookup takes any post with pictures (red on loose_read)
rd crates/aib-store/src/threads.rs \
   "     WHERE m.to_key = m.thread_id AND j.type = 'text' AND j.value = ?1" \
   "     WHERE m.to_key = m.thread_id AND j.type = 'text' AND j.value != ?1"
# MR7 a picture is kept with its place (red on kept_with_place)
un '    write_new(dir, &file, &without_meta(bytes)).map_err(|_| "internal")?;' \
   '    write_new(dir, &file, bytes).map_err(|_| "internal")?;' \
   a_picture_too_many_pixels_is_refused
# MR8 one kept before is read back with its place (red on old_place_read)
un '    Some((kind, without_meta(&b).into_owned()))' \
   '    Some((kind, b))' \
   a_picture_kept_before_is_read_back_without_its_place
# MR9 too many pixels kept (red on put Err)
un '    if too_big(bytes) {' \
   '    if too_big(bytes) && false {' \
   a_picture_too_many_pixels_is_refused
# MR10 width plus height for pixels (red on pixels_taken)
un '        w > SIDE_MAX || h > SIDE_MAX || u64::from(w) * u64::from(h) > PIXELS_MAX' \
   '        w > SIDE_MAX || h > SIDE_MAX || u64::from(w) + u64::from(h) > PIXELS_MAX' \
   a_picture_too_many_pixels_is_refused
# MR11 a JPEG keeps its APP1 and loses its APP0 (red on exif_kept)
un 'const JPEG_META: [u8; 2] = [0xe1, 0xed];' \
   'const JPEG_META: [u8; 2] = [0xe0, 0xed];' \
   a_pictures_place_and_camera_are_taken_out_and_the_rest_kept
# MR12 a PNG keeps its tEXt (red on png_text_kept)
un 'const PNG_META: [&[u8]; 4] = [b"eXIf", b"tEXt", b"zTXt", b"iTXt"];' \
   'const PNG_META: [&[u8]; 4] = [b"eXIf", b"teXt", b"zTXt", b"iTXt"];' \
   a_pictures_place_and_camera_are_taken_out_and_the_rest_kept
# MR13 a WebP's VP8X still says EXIF (red on webp_flag_kept)
un '                *f &= !0x0c;' \
   '                *f &= !0x04;' \
   a_pictures_place_and_camera_are_taken_out_and_the_rest_kept
# MR14 a picture on a post is pruned (red on posted_or_fresh_pruned)
un '            if !id_ok(id) || (ext_of_ext(ext).is_none() && ext != TEXT_EXT) || held.contains(id) {' \
   '            if !id_ok(id) || (ext_of_ext(ext).is_none() && ext != TEXT_EXT) || (held.contains(id) && false) {' \
   a_picture_on_a_post_or_kept_within_the_hour_is_never_pruned
# MR15 one kept within the hour is pruned (red on posted_or_fresh_pruned)
un '        } else if when > young {' \
   '        } else if when > young && false {' \
   a_picture_on_a_post_or_kept_within_the_hour_is_never_pruned
# MR16 the post does not say its pictures' size (red on no_meta)
rd crates/aibd/src/threads.rs '        if let Some(meta) = p.item.get("media_meta") {' \
   '        if let Some(meta) = p.item.get("media_meta_x") {'
# MR17 a picture's size is not read from its header (red on no_meta)
rd crates/aibd/src/media.rs '                let (w, h) = size_of(&b).unzip();' \
        '                let (w, h) = size_of(&b).filter(|_| false).unzip();'
# MR18 (afb95 REVIEW-batch-1216 N1) a GIF's XMP kept (red on gif_xmp_kept)
un '        Some("image/gif") => gif_strip(b),' '        Some("image/gif") => gif_strip(b).filter(|_| false),' a_gifs_xmp_and_comment_go_and_its_loop_count_stays
# MR19 a GIF's loop count dropped with the rest (red on gif_rest_changed)
un '                if (app && !looped) || label == 0xfe || label == 0x01 {' '                if (app && !(looped && false)) || label == 0xfe || label == 0x01 {' a_gifs_xmp_and_comment_go_and_its_loop_count_stays
# MR20 a GIF's comment kept (red on gif_xmp_kept)
un '                if (app && !looped) || label == 0xfe || label == 0x01 {' '                if (app && !looped) || label == 0xfd || label == 0x01 {' a_gifs_xmp_and_comment_go_and_its_loop_count_stays
# MR21 (afb95 REVIEW-rv1216 N1a) what follows a GIF's trailer carried (red on gif_tail_kept)
un '    out.push(0x3b);' '    out.extend_from_slice(b.get(i..)?);' a_gifs_xmp_and_comment_go_and_its_loop_count_stays
# MR22 (N1b) a NETSCAPE2.0 with more than its loop count kept (red on gif_fat_loop_kept)
un '                    && end == i + 19;' '                    && end >= i + 19;' a_gifs_xmp_and_comment_go_and_its_loop_count_stays
# MR23 (N1c) a GIF's plain text extension kept (red on gif_text_kept)
un '                if (app && !looped) || label == 0xfe || label == 0x01 {' '                if (app && !looped) || label == 0xfe || label == 0x02 {' a_gifs_xmp_and_comment_go_and_its_loop_count_stays
# MR24 (N1d) a picture whose parts do not read not said kept (red on unread_not_said)
un '        _ => (std::borrow::Cow::Borrowed(b), true),' '        _ => (std::borrow::Cow::Borrowed(b), false),' a_gifs_xmp_and_comment_go_and_its_loop_count_stays
# MR25 what follows a PNG's IEND carried (red on png_tail_kept)
un '    if !dropped && b.len() == i {' '    if !dropped {' what_follows_a_pngs_end_goes
