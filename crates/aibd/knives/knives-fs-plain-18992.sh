#!/usr/bin/env bash
# aib-knives: os=unix
# FP1–FP8 (18992 12-17; DESIGN-artifact-post-aibd r2, afb95 r44-integration N1): the shared
# fs_plain reads a plain file only, at most max bytes; makes a folder under a plain folder with no
# link at any level; writes a new file never over another, owner only. Each, broken, turns its own
# test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
fp() { python3 -I scripts/knife.py crates/aibd/src/fs_plain.rs "$1" "$2" --expect-fail "fs_plain::tests::$3" \
  -- cargo test -p aibd --locked --lib "fs_plain::tests::$3"; }
# FP1 a read follows a link (reason: link_followed)
fp '        o.custom_flags(nix::fcntl::OFlag::O_NOFOLLOW.bits());' '        o.custom_flags(nix::fcntl::OFlag::O_NOFOLLOW.bits() & 0);' a_plain_read_takes_a_plain_file_only
# FP2 one byte over max is read (reason: over_max_read)
fp '    if bytes.len() as u64 > max {' '    if bytes.len() as u64 > max + 1 {' a_plain_read_takes_a_plain_file_only
# FP3 a name of more than one part is taken (reason: not_one_part)
fp '    if !one_part(name) {' '    if !one_part(name) && name.is_empty() {' a_folder_is_made_with_no_link_at_any_level
# FP4 a folder above that is a link is gone through (reason: link_above_taken)
fp '    if !is_plain_dir(root) {' '    if !is_plain_dir(root) && root.as_os_str().is_empty() {' a_folder_is_made_with_no_link_at_any_level
# FP5 a link in the folder's place is taken (reason: link_folder_taken)
fp '    if !is_plain_dir(&d) {' '    if !is_plain_dir(&d) && d.as_os_str().is_empty() {' a_folder_is_made_with_no_link_at_any_level
# FP6 a new file is written over one (reason: written_over)
fp '    o.write(true).create_new(true);' '    o.write(true).create(true).truncate(true);' a_new_file_is_never_written_over_one
# FP7 a new file is readable by others (reason: not_owner_only)
fp '        o.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);' '        o.mode(0o644).custom_flags(nix::libc::O_NOFOLLOW);' a_new_file_is_never_written_over_one
# FP8 afb95 REVIEW-r45 M1: a folder that is a link one level down counts as inside (reason: link_folder_inside)
fp '        if !is_plain_dir(&at) {' '        if !is_plain_dir(&at) && at.as_os_str().is_empty() {' under_a_root_means_no_link_at_any_level
echo "knives-fs-plain: 全咬"
