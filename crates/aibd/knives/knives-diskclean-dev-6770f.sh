#!/usr/bin/env bash
# aib-knives: os=unix
# DC1–DC20, OD3–OD4 (6770f; DESIGN-diskclean-dev-big-6770f-1128 r1, 3e53b PRE-READ-diskclean-dev-big M1 /
# L1–L4 / N1–N2; rules DESIGN-diskclean-release-leftovers-ebab8-1128 r3): a build cache is told by
# cargo's marks and shape, never its name; source trees, the home folder and links are never
# listed; one changed in three days, locked, or used by a process or an open seat is left alone;
# processes or seats that cannot be read list none; the search and the sizes are bounded; a
# folder swapped after the scan is not moved; big items are listed with no id; each row says what
# deleting does; Windows looks under the profile Known Folder; the window names the full paths
# and how they were told. Each, broken, turns its own test red and still builds under
# -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
kv() { python3 -I scripts/knife.py crates/aibd/src/disk_clean_dev.rs "$1" "$2" --expect-fail "disk_clean_dev::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean_dev::tests::$3"; }
kd() { python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# DC1 a tag that is not cargo's (pytest's) is taken for cargo's
kv '        && head.windows(5).any(|w| w.eq_ignore_ascii_case(b"cargo"))' '        && (head.windows(5).any(|w| w.eq_ignore_ascii_case(b"cargo")) || !head.is_empty()) // knife' a_build_cache_is_told_by_cargos_marks_and_shape_never_by_its_name
# DC12 a tag with no .fingerprint / deps is enough
kv '    if !info || !profiles.iter().any(|p| built(p)) {' '    if !info && !profiles.iter().any(|p| built(p)) { // knife' a_build_cache_is_told_by_cargos_marks_and_shape_never_by_its_name
# DC13 a name cargo does not make at the first level is let through
kv $'        } else {\n            return Err("not_cargo_shape");\n        }' '        }' a_build_cache_is_told_by_cargos_marks_and_shape_never_by_its_name
# DC2 a tag that is a link is followed
kv '    if !tag.symlink_metadata().is_ok_and(|m| m.is_file()) {' '    if !tag.metadata().is_ok_and(|m| m.is_file()) { // knife' source_trees_the_home_and_links_are_never_listed
# DC14 a folder with Cargo.toml or .git in it is not said to be source
kv '        if name == ".git" || name == "Cargo.toml" {' '        if name == ".git" && name == "Cargo.toml" { // knife' source_trees_the_home_and_links_are_never_listed
# DC14b the home folder itself may be a build cache
kv '    if t == root {' '    if t == root && t.as_os_str().is_empty() { // knife' source_trees_the_home_and_links_are_never_listed
# DC15 at apply, a part of the path that is a link is followed
kv '        let m = p.symlink_metadata().map_err(|_| "changed")?;' '        let m = p.metadata().map_err(|_| "changed")?; // knife' source_trees_the_home_and_links_are_never_listed
# DC15c a link at a build cache's first level is let through
kv $'        if is_link(&m) {\n            return Err("link");\n        }\n        if name == ".rustc_info.json" {' '        if name == ".rustc_info.json" {' source_trees_the_home_and_links_are_never_listed
# DC3 a build cache changed in the last three days is listed
kv '        Some(s) if now.saturating_sub(s) >= IDLE_SECS => {}' '        Some(s) if now.saturating_sub(s) >= IDLE_SECS || s > 0 => {} // knife' a_build_cache_changed_lately_or_in_use_is_left_alone
# DC4 a held lock is not in use
kv '            if file.try_lock_shared().is_err() {' '            if file.try_lock_shared().is_err() && f.as_os_str().is_empty() { // knife' a_build_cache_changed_lately_or_in_use_is_left_alone
# DC17 a lock name that is not a plain file is checked as one
kv '                Ok(m) if is_link(&m) || !m.is_file() => return true,' '                Ok(m) if is_link(&m) && !m.is_file() => return true, // knife' a_build_cache_changed_lately_or_in_use_is_left_alone
# DC17b a lock file that is not there is made
kv '                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,' '                Err(e) if e.kind() == std::io::ErrorKind::NotFound => { let _ = std::fs::File::create(&f); continue } // knife' a_build_cache_changed_lately_or_in_use_is_left_alone
# DC5 a process in the work tree (not the cache itself) does not hold it
kv '        .any(|p| p.paths.iter().any(|a| under(a, t) || under(a, place)))' '        .any(|p| p.paths.iter().any(|a| under(a, t) || under(a, &place.join(".git")))) // knife' a_build_cache_changed_lately_or_in_use_is_left_alone
# DC5b the work tree is never found (only the cache itself is looked at)
kv '        .find(|a| a.join(".git").symlink_metadata().is_ok())' '        .find(|a| a.join(".git").is_file()) // knife' a_build_cache_changed_lately_or_in_use_is_left_alone
# DC6 an open seat in the work tree does not hold it
kv '        || seats.iter().any(|s| under(s, place))' '        || seats.iter().any(|s| under(s, place) && s == place) // knife' a_build_cache_changed_lately_or_in_use_is_left_alone
# DC18 seats that cannot be read are taken as none open
kv $'    let Some(seats) = seats else {\n        return (Vec::new(), vec![skip(None, "seats_unreadable")]);\n    };' '    let seats = seats.unwrap_or(&[]); // knife' unread_processes_or_seats_list_no_build_cache
# DC18b at apply, seats that cannot be read are taken as none open
kv $'    let Some(seats) = seats else {\n        return Err("seats_unreadable");\n    };' '    let seats = seats.unwrap_or(&[]); // knife' unread_processes_or_seats_list_no_build_cache
# DC7 the search goes one level deeper than its bound
kv '            } else if depth + 1 < lim.depth {' '            } else if depth < lim.depth { // knife' the_search_and_the_sizes_are_bounded
# DC7b the search looks at any number of folders
kv '        if looked > lim.dirs || Instant::now() >= until {' '        if (looked > lim.dirs && lim.dirs == 0) || Instant::now() >= until { // knife' the_search_and_the_sizes_are_bounded
# DC8 a size not measured in time is still a row
kv '        if !m.complete {' '        if !m.complete && m.bytes == u64::MAX { // knife' the_search_and_the_sizes_are_bounded
# DC8b a size is measured past its deadline
kv '        if Instant::now() >= until {' '        if Instant::now() >= until && until.elapsed() > Duration::MAX / 2 { // knife' the_search_and_the_sizes_are_bounded
# DC19 a file with two links is counted twice
kv '            if linked_file(&m).is_some_and(|k| !seen.insert(k)) {' '            if linked_file(&m).is_some_and(|k| !seen.insert(k)) && m.len() == 0 { // knife' the_search_and_the_sizes_are_bounded
# DC9 a big item carries an id
kv '        "key": format!("b_{}", b.key), "what": b.what.word(), "app": b.app, "path": p,' '        "key": format!("b_{}", b.key), "id": b.key, "what": b.what.word(), "app": b.app, "path": p, // knife' big_items_are_listed_with_no_id_a_clean_takes
# DC10b a build cache does not say what deleting it does
kv '        BUILD_WHY => "next_build_slower",' '        BUILD_WHY => "unknown", // knife' each_row_says_what_deleting_it_does
# DC10 the page's rows do not say what deleting does
kd '            "if_deleted": crate::disk_clean_dev::if_deleted(c.why),' '            "if_deleted": crate::disk_clean_dev::if_deleted(c.rule), // knife' disk_clean_dev::tests::each_row_says_what_deleting_it_does
# DC16 a build cache swapped after the scan is planned as a move (the plan's own look: the look right before the
#      move answers "changed" too, so the test of the whole apply cannot tell; that look is DC4b of knives-disk-clean-6770f.sh)
kd '            Ok(_) if ident(&row.path) == Some(row.ident) => {}' '            Ok(_) if ident(&row.path) == Some(row.ident) || row.why == crate::disk_clean_dev::BUILD_WHY => {} // knife' disk_clean_dev::tests::the_plan_does_not_take_a_build_cache_swapped_after_the_scan
# DC11 Windows reads the profile folder from the environment
kd '                profile: aib_sys::winshortcut::profile_folder(),' '                profile: std::env::var_os("USERPROFILE").map(PathBuf::from), // knife' disk_clean_dev::tests::windows_looks_under_the_profile_known_folder_and_finds_the_disk_images
# DC11b the Windows build caches are looked for under LocalAppData
kd $'        Root::Profile,\n        &[],\n        Keep::Build,' $'        Root::LocalAppData,\n        &[],\n        Keep::Build,' disk_clean_dev::tests::windows_looks_under_the_profile_known_folder_and_finds_the_disk_images
# DC20 the window does not say a build cache was told by cargo's marks
kd '        resource.push_str(BUILD_TOLD);' '        resource.push_str(BUILD_TOLD.get(..0).unwrap_or_default()); // knife' disk_clean::tests::the_window_names_build_caches_full_paths_and_how_they_were_told
# DC20b the window shows three paths with build caches among them
kd $'        5\n    } else {\n        3' $'        rows.len().min(3)\n    } else {\n        3' disk_clean::tests::the_window_names_build_caches_full_paths_and_how_they_were_told
# OD3 (f163c REVIEW-chain-6770f-f163c-1b78c277 L2) a build row and a big item are sized by their length (a sparse image says terabytes)
kv '            total = total.saturating_add(aib_sys::ondisk::bytes(&q, &m));' '            total = total.saturating_add(m.len()); // knife' a_sparse_disk_image_is_shown_by_what_it_holds
# OD4 (same) a row of the other rules is sized by its length
kd '            total = total.saturating_add(aib_sys::ondisk::bytes(&q, &m));' '            total = total.saturating_add(m.len()); // knife' disk_clean_dev::tests::a_sparse_disk_image_is_shown_by_what_it_holds
# N7 (f163c REVIEW-chain 1b78) a folder named like a triple with no build in it makes a build cache
kv '            if !sub.iter().any(|s| built(s)) {' '            if !sub.iter().any(|s| built(s)) && false { // knife' a_build_cache_is_told_by_cargos_marks_and_shape_never_by_its_name
echo "diskclean-dev knives: 33/33 bite"
