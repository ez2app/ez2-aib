#!/usr/bin/env bash
# aib-knives: os=unix
# RC1–RC5, US1–US6 (18992 12-09; DECISION-v2-release §3, afb95 CHECKLIST-aibcapture-release-wf §4–5):
# `aibd install` places aib-capture beside aibd (a plain file, 555, not into a folder others can
# write, an old one taken away when there is none to place), and staging an update fetches the
# same release's aib-capture with it (listed, in SHA256SUMS, its size and SHA-256), macOS only.
# Each, broken, turns its own test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ri() { python3 -I scripts/knife.py crates/aibd/src/install.rs "$1" "$2" \
  --expect-fail "install::tests::$3" \
  -- cargo test -p aibd --locked --lib "install::tests::$3"; }
us() { python3 -I scripts/knife.py crates/aibd/src/update_stage.rs "$1" "$2" \
  --expect-fail "update_stage::tests::$3" \
  -- cargo test -p aibd --locked --lib "update_stage::tests::$3"; }
# RC1 install does not place aib-capture (reason: capture_not_placed)
ri '        out.say(place_capture(&h.exe, &dir));' '        let _ = (place_capture as fn(&Path, &Path) -> String, &h.exe, &dir);' install_places_aib_capture_beside_aibd
# RC2 aib-capture left writable by its owner (reason: capture_mode)
ri '    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o555))' '    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))' install_places_aib_capture_beside_aibd
# RC3 a link beside aibd is followed (reason: link_taken)
ri '        Ok(m) if m.file_type().is_file() => {}' '        Ok(m) if m.file_type().is_file() || m.file_type().is_symlink() => {}' a_linked_aib_capture_or_an_open_folder_is_not_placed
# RC4 a folder the group can write is taken (reason: open_folder_taken)
ri '    match m.permissions().mode() & 0o022 {' '    match m.permissions().mode() & 0o002 {' a_linked_aib_capture_or_an_open_folder_is_not_placed
# RC5 the old aib-capture stays beside the new aibd (reason: old_capture_left)
ri '            Ok(_) => match std::fs::remove_file(&to) {' '            Ok(_) => match Ok::<(), std::io::Error>(()) {' without_aib_capture_the_install_passes_and_an_old_one_goes
# US1 a macOS stage without aib-capture (reason: capture_not_staged)
us '    if os != "macos" {' '    if os != "macos" || !version.is_empty() {' a_checked_file_is_staged
# US2 aib-capture's SHA-256 not compared (reason: not_refused)
us '            if csha != cwant {' '            if csha != cwant && csha.is_empty() {' without_its_aib_capture_nothing_is_staged
# US3 aib-capture missing from SHA256SUMS staged without it (reason: not_refused)
us '        Some((c, _)) => Some(sum_for(&sums, c).ok_or("capture_sum_missing")?),' '        Some((c, _)) => sum_for(&sums, c),' without_its_aib_capture_nothing_is_staged
# US4 aib-capture not listed is fetched anyway (reason: not_refused)
us '            let s = asset_size(list, &tag, &c, CAPTURE_MAX).ok_or("capture_not_listed")?;' '            let s = asset_size(list, &tag, &c, CAPTURE_MAX).unwrap_or(CAPTURE_MAX);' without_its_aib_capture_nothing_is_staged
# US5 a short aib-capture is taken (reason: not_refused)
us '            if cbytes.len() as u64 != *csize {' '            if cbytes.len() as u64 > *csize {' without_its_aib_capture_nothing_is_staged
# US6 Windows asks for an aib-capture too (reason: capture_fetched_on_windows)
us '    if os != "macos" {' '    if os == "linux" {' windows_stages_no_aib_capture
echo "knives-release-capture: 全咬"
