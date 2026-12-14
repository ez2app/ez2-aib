#!/usr/bin/env bash
# aib-knives: os=any
# 分類夾 r2 knives NF1 NF3–NF5 NF9b NF10 NF12 NF14 NF15 (DESIGN-分類夾正式版-9ad07-1215 r2 §6, two
# reviews passed; 寫碼附記 4): the store's rules of a page's folder tree. Each, broken, turns its own
# test red. Run from the repo root. (aibd's knives of the same design: crates/aibd/knives/knives-nav-folders-9ad07.sh)
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
nf() { python3 -I scripts/knife.py crates/aib-store/src/nav_folders.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-store --locked --lib "nav_folders::tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS nav_folders.rs: $3" >&2; }; }
# NF1 a change read at an old rev is written (reason: stale_rev_written)
nf '            if rev != if_rev {' '            if rev != if_rev && if_rev < 0 {' a_change_read_at_an_old_rev_writes_nothing
# NF3 a folder moved under itself (reason: loop_taken)
nf '                if t.under(p, folder_id) {' '                if t.under(p, folder_id) && false {' a_folder_is_not_moved_under_itself
# NF4 the fifth level taken (reason: fifth_taken)
nf 'pub const DEPTH_MAX: usize = 4;' 'pub const DEPTH_MAX: usize = 5;' the_fourth_level_is_taken_and_the_fifth_refused
# NF5 a delete leaves what was in the folder behind (reason: kid_not_moved_up)
# (under -Dwarnings the knife must leave every name used: it empties the folder list inside empty_into, so `from` and empty_into stay in use)
nf '        let fs = self.kids(Some(from));' '        let fs: Vec<String> = Vec::new();' a_delete_moves_its_contents_up_and_a_restore_takes_them_back
# NF9b a folder of the other page found here (reason: other_tab_taken)
nf $'deleted_unix, undo FROM nav_folders\n         WHERE tab = ?1' $'deleted_unix, undo FROM nav_folders\n         WHERE tab = ?1 OR 1 = 1' a_folder_of_the_other_page_is_not_found_here
# NF10 a 201st folder taken (reason: over_max_taken)
nf 'pub const FOLDERS_MAX: usize = 200;' 'pub const FOLDERS_MAX: usize = 201;' the_200th_folder_is_taken_and_the_201st_refused
# NF12 a deleted folder cleared at six days (reason: cleared_too_soon)
nf 'pub const KEEP_DELETED_S: i64 = 7 * 24 * 3600;' 'pub const KEEP_DELETED_S: i64 = 6 * 24 * 3600;' a_deleted_folder_is_kept_six_days_and_cleared_at_eight
# NF14 rows naming what is gone count toward the limit (reason: gone_row_not_cleared)
nf '.filter(|r| !r.gone && exists.as_ref().is_none_or(|e| e.contains(&r.key)))' '.filter(|r| !r.gone)' the_item_limit_counts_what_exists_and_clears_only_what_is_gone
# NF15 a restore not checked for depth (reason: restore_not_checked)
nf '            if back_f.iter().any(|k| d + t.height(k) > DEPTH_MAX) {' '            if back_f.iter().any(|k| d + t.height(k) > DEPTH_MAX) && false {' a_restore_checks_the_depth_again
# NF0 the control: a change to a comment only must leave every test these knives use green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name NF0 \
  --mark crates/aib-store/src/nav_folders.rs '/// The two pages that have folders.' \
  --run 'test nav_folders::tests::=13' --tail nav_folders::tests:: \
  -- cargo test -p aib-store --locked --lib nav_folders::tests:: || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS NF0 control" >&2; }
if [ -n "$KNIFE_MISS" ]; then echo "knives-nav-folders-store: ${#KNIFE_MISS} 把沒咬" >&2; exit 1; fi
echo "knives-nav-folders-store: 全咬"
