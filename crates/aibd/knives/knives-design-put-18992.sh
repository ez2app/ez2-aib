#!/usr/bin/env bash
# aib-knives: os=unix
# DP1–DP7 (18992 12-17; DESIGN-artifact-post-aibd r2, afb95 r2 L1 N1 N2): design_put names the
# copy itself (the page's name never in the path), by the picture's real kind; takes only a
# picture the page kept; only its own keys; no secret-like title or note; says it is shared; never
# writes through a design folder that is a link. Each, broken, turns its own test red and still
# builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
dp() { python3 -I scripts/knife.py crates/aibd/src/design_put.rs "$1" "$2" --expect-fail "design_put::tests::$3" \
  -- cargo test -p aibd --locked --lib "design_put::tests::$3"; }
# DP1 art_design_name_from_aibd: the page's name reaches the file name (reason: name_not_aibds)
dp '    let file = file_name(&date, ext)?;' '    let file = format!("{}{}", name.replace("/", "_").replace(".", "_"), file_name(&date, ext)?);' the_name_comes_from_aibd_never_from_the_page
# DP2 the extension is not the picture's kind (reason: ext_not_its_kind)
dp '        .map(|(_, e)| *e)' '        .map(|(_, e)| if e.is_empty() { *e } else { "png" })' the_name_comes_from_aibd_never_from_the_page
# DP3 shared not said (reason: shared_not_said)
dp '        "shared": true,' '        "shared": false,' the_name_comes_from_aibd_never_from_the_page
# DP4 a seat's picture is saved (reason: seat_media_saved)
dp '    if !crate::media::from_page(id) {' '    if !crate::media::from_page(id) && id.is_empty() {' only_a_picture_the_page_kept_is_saved
# DP5 a key that is not the act's is taken (reason: path_key_taken)
dp '        .all(|k| matches!(k.as_str(), "type" | "media_id" | "name" | "note"))' '        .all(|k| matches!(k.as_str(), "type" | "media_id" | "name" | "note" | "path"))' only_a_picture_the_page_kept_is_saved
# DP6 a secret-like note is kept (reason: secret_note_kept)
dp '    if crate::chat_keep::secretish(&t) {' '    if crate::chat_keep::secretish(&t) && t.is_empty() {' only_a_picture_the_page_kept_is_saved
# DP7 art_design_no_link: a design folder that is a link is written through (reason: link_followed)
dp '    let dir = crate::fs_plain::dir_in(pending, DIR).map_err(|_| {' '    let dir = crate::fs_plain::dir_in(pending, DIR).or_else(|_| std::io::Result::Ok(pending.join(DIR))).map_err(|_: std::io::Error| {' a_design_folder_that_is_a_link_is_refused
echo "knives-design-put: 全咬"
