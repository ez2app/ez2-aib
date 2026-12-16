#!/usr/bin/env bash
# aib-knives: os=unix
# PV1–PV8 (18992 12-16; 9ad07 r41 ledger #10, afb95 REVIEW-r41-plans #10): the preview gets
# copies of the owner's project cards and library index in its own home, made by this aibd:
# each file opened without following a link, a hard link refused, a link the preview put where
# a copy goes not written through, the library itself never handed, a copy that fails leaves no
# library (never the original), last start's copy taken away.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
pc() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" \
  --expect-fail the_preview_gets_a_copy_of_the_project_cards_never_the_originals \
  -- cargo test -p aibd --locked --lib preview::copy_tests::the_preview_gets_a_copy_of_the_project_cards_never_the_originals; }
pl() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" \
  --expect-fail the_preview_gets_a_copy_of_the_library_index_never_the_library \
  -- cargo test -p aibd --locked --lib preview::copy_tests::the_preview_gets_a_copy_of_the_library_index_never_the_library; }
# PV1 a project folder that is a link is followed (red on link_followed)
pc '    let dflags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;' \
   '    let dflags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_CLOEXEC;'
# PV2 an index file that is a link is followed (red on link_followed link)
pl '    let fflags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;' \
   '    let fflags = OFlag::O_RDONLY | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;'
# PV3 a card with a second name (hard link) is copied (red on copied_count / hard_link_copied)
pc '    if m.nlink() != 1 {' \
   '    if m.nlink() == 0 {'
# PV4 a link the preview put where a copy goes is written through (red on written_through_link)
pc $'    for p in dirs {\n        d = at::dir(&d, p, true).map_err(|_| "copy_link_or_odd")?;' \
   $'    let mut q = base.to_path_buf();\n    for p in dirs {\n        q.push(p);\n        d = at::open_dir(&q).or_else(|_| at::dir(&d, p, true)).map_err(|_| "copy_link_or_odd")?;'
# PV5 the library itself handed to the preview (red on library_itself_handed)
pl '    made.map(|()| copy)' \
   '    made.map(|()| if copy.is_dir() { root.clone() } else { copy })'
# PV6 a copy that fails falls back to the original (red on fell_back_to_original)
pl $'    if made.is_err() {\n        let _ = std::fs::remove_dir_all(&copy);' \
   $'    if made.is_err() {\n        let _ = std::os::unix::fs::symlink(root, &copy);'
# PV7 an unsafe brain path made (red on unsafe_path_made)
pl '        if active && aib_store::brain_notes::rel_path_ok(p) {' \
   '        if active && (aib_store::brain_notes::rel_path_ok(p) || p.starts_with("..")) {'
# PV8 last start's copy kept (red on stale_copy_kept)
pl '    } else if copy.exists() {' \
   '    } else if copy.exists() && !copy.is_dir() {'
