#!/usr/bin/env bash
# aib-knives: os=unix
# PV1–PV12 (18992 12-16/17; 9ad07 r41 ledger #10, afb95 REVIEW-r41-plans #10 and REVIEW-r41-code
# C1): the preview gets copies of the owner's project cards and library index in its own home,
# made by this aibd: each source file opened without following a link, a hard link refused;
# every piece of the preview's side opened from its own folder down without following a link
# (a link it left to the owner's home, Ez2 or Vault removes and writes nothing of the owner's);
# the library itself never handed; a copy that fails leaves no library (never the original);
# last start's copy taken away.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
pc() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" \
  --expect-fail the_preview_gets_a_copy_of_the_project_cards_never_the_originals \
  -- cargo test -p aibd --locked --lib preview::copy_tests::the_preview_gets_a_copy_of_the_project_cards_never_the_originals; }
pl() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" \
  --expect-fail the_preview_gets_a_copy_of_the_library_index_never_the_library \
  -- cargo test -p aibd --locked --lib preview::copy_tests::the_preview_gets_a_copy_of_the_library_index_never_the_library; }
po() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" \
  --expect-fail a_preview_link_to_the_owners_library_removes_nothing \
  -- cargo test -p aibd --locked --lib preview::copy_tests::a_preview_link_to_the_owners_library_removes_nothing; }
ph() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" \
  --expect-fail a_preview_link_to_the_owners_home_gets_no_card_written \
  -- cargo test -p aibd --locked --lib preview::copy_tests::a_preview_link_to_the_owners_home_gets_no_card_written; }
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
pc '            let n = at::dir(here, p, true).map_err(|_| super::PREVIEW_HOME_UNSAFE)?;' \
   '            let n = at::dir(here, p, true).or_else(|_| openat(here, *p, OFlag::O_RDONLY | OFlag::O_DIRECTORY, Mode::empty()).map_err(std::io::Error::from)).map_err(|_| super::PREVIEW_HOME_UNSAFE)?;'
# PV5 the library itself handed to the preview (red on library_itself_handed)
pl '    made.map(|()| library_copy_at(&dir.join("home")))' \
   '    made.map(|()| if dir.exists() { root.clone() } else { library_copy_at(&dir.join("home")) })'
# PV6 a copy that fails falls back to the original (red on fell_back_to_original)
pl $'    if made.is_err() {\n        let _ = copy_at::take_away(&ez2, vault_name);' \
   $'    if made.is_err() {\n        let _ = copy_at::take_away(&ez2, vault_name).and(std::os::unix::fs::symlink(root, library_copy_at(&dir.join("home"))).map_err(|_| "fell_back"));'
# PV7 an unsafe brain path made (red on unsafe_path_made)
pl '        if active && aib_store::brain_notes::rel_path_ok(p) {' \
   '        if active && (aib_store::brain_notes::rel_path_ok(p) || p.starts_with("..")) {'
# PV8 last start's copy kept (red on stale_copy_kept)
pl '    copy_at::take_away(&ez2, vault_name)?;' \
   '    copy_at::take_away(&ez2, ez2_name)?;'
# PV9 a link the preview left to the owner's Ez2 / home is followed: the owner's library goes (red on owner_library_removed)
po '            let n = at::dir(here, p, true).map_err(|_| super::PREVIEW_HOME_UNSAFE)?;' \
   '            let n = at::dir(here, p, true).or_else(|_| openat(here, *p, OFlag::O_RDONLY | OFlag::O_DIRECTORY, Mode::empty()).map_err(std::io::Error::from)).map_err(|_| super::PREVIEW_HOME_UNSAFE)?;'
# PV10 a link the preview left to the owner's .ez2-aib / home is followed: the owner's card is written (red on owner_card_written)
ph '            let n = at::dir(here, p, true).map_err(|_| super::PREVIEW_HOME_UNSAFE)?;' \
   '            let n = at::dir(here, p, true).or_else(|_| openat(here, *p, OFlag::O_RDONLY | OFlag::O_DIRECTORY, Mode::empty()).map_err(std::io::Error::from)).map_err(|_| super::PREVIEW_HOME_UNSAFE)?;'
# PV11 a link the preview left as Vault is taken as last start's copy (red on owner_library_removed home/Ez2/Vault)
po '        if SFlag::from_bits_truncate(st.st_mode) & SFlag::S_IFMT != SFlag::S_IFDIR {' \
   '        if SFlag::from_bits_truncate(st.st_mode) & SFlag::S_IFMT != SFlag::S_IFDIR && st.st_nlink == 0 {'
# PV12 (afb95 REVIEW-r41-code N5) a preview with a link on its side is started (red on preview_started_unsafe)
ps() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" \
  --expect-fail a_preview_with_a_link_on_its_side_is_not_started \
  -- cargo test -p aibd --locked --lib preview::copy_tests::a_preview_with_a_link_on_its_side_is_not_started; }
ps $'    if projects == Err(PREVIEW_HOME_UNSAFE) || lib == Err(PREVIEW_HOME_UNSAFE) {\n        return Err(std::io::Error::other(PREVIEW_HOME_UNSAFE));' \
   $'    if projects == Err(PREVIEW_HOME_UNSAFE) && lib == Err(PREVIEW_HOME_UNSAFE) {\n        return Err(std::io::Error::other(PREVIEW_HOME_UNSAFE));'
