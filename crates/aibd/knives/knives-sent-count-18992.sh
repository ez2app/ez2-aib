#!/usr/bin/env bash
# aib-knives: os=any
# SC1–SC27 (18992 12-17; 9ad07 DESIGN-sent-count-autofav r1, afb95 L1–L3): the sent history
# counts each sentence on one entry; the 6th send makes an automatic favourite once and never
# again after the person takes it off; a sentence pushed out keeps counting by an HMAC only;
# an older file is merged once after a backup; one idem_key counts once. Each, broken, turns
# its own test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
sc() { python3 -I scripts/knife.py crates/aibd/src/chat_keep.rs "$1" "$2" --expect-fail "chat_keep::tests::$3" \
  -- cargo test -p aibd --locked --lib "chat_keep::tests::$3"; }
# SC1 the same sentence twice is two entries (reason: same_sentence_two_entries)
sc '    let earlier = d.history.iter().position(|e| normal(&e.text) == k);' '    let earlier = d.history.iter().position(|e| normal(&e.text) == k && e.text.is_empty());' sends_of_one_sentence_are_counted_on_one_entry
# SC2 white space makes another sentence (reason: same_sentence_not_counted)
sc '    t.split_whitespace().collect::<Vec<_>>().join(" ")' '    t.trim().to_owned()' sends_of_one_sentence_are_counted_on_one_entry
# SC3 the seat it went to is not kept (reason: to_not_kept)
sc '            to: to.to_owned(),' '            to: to.chars().take(0).collect(),' sends_of_one_sentence_are_counted_on_one_entry
# SC4 the 5th send makes the favourite (reason: auto_fav_too_early)
sc '    if count > AUTO_FAV_AFTER && !is_fav && !auto_off && d.favorites.len() < FAV_KEEP_MAX {' '    if count >= AUTO_FAV_AFTER && !is_fav && !auto_off && d.favorites.len() < FAV_KEEP_MAX {' the_sixth_send_makes_a_favourite_once_and_not_after_it_is_taken_off
# SC5 a taken-off favourite comes back on its own (reason: auto_fav_after_taken_off)
sc '    let auto_off = h.as_ref().is_none_or(|h| d.auto_off.contains(h));' '    let auto_off = h.as_ref().is_none_or(|h| d.auto_off.contains(h) && h.is_empty());' the_sixth_send_makes_a_favourite_once_and_not_after_it_is_taken_off
# SC6 taking an automatic favourite off is not remembered (reason: auto_fav_after_taken_off)
sc '            if !d.auto_off.contains(&h) {' '            if !d.auto_off.contains(&h) && h.is_empty() {' the_sixth_send_makes_a_favourite_once_and_not_after_it_is_taken_off
# SC7 a favourite's count is not kept up (reason: fav_count_not_kept)
sc '        f.count = count;' '        f.count = count.min(AUTO_FAV_AFTER + 1);' the_sixth_send_makes_a_favourite_once_and_not_after_it_is_taken_off
# SC8 a sentence pushed out starts again from 0 (reason: count_dropped)
sc '            Some(i) => d.counts.remove(i).count,' '            Some(i) => d.counts.remove(i).count * 0,' a_sentence_pushed_out_keeps_counting_by_hash_only
# SC9 a pushed-out sentence's text is kept beside its count (reason: text_kept_after_push_out)
sc '                h: mac(key, &normal(&old.text)),' '                h: format!("{}{}", mac(key, &normal(&old.text)), old.text),' a_sentence_pushed_out_keeps_counting_by_hash_only
# SC10 the hash is not an HMAC (reason: not_hmac)
sc '        .chain_update(pad(0x5c))' '        .chain_update(pad(0x36))' the_hash_is_an_hmac_under_this_folders_key
# SC11 the key is not random (reason: key_not_random)
sc '    getrandom::fill(&mut k).map_err(|_| KEY_NOT_MADE)?;' '    getrandom::fill(&mut k[..0]).map_err(|_| KEY_NOT_MADE)?;' the_hash_is_an_hmac_under_this_folders_key
# SC12 one idem_key counts every time (reason: idem_counted_twice)
sc '        if d.idem_seen.iter().any(|x| x == k) {' '        if d.idem_seen.iter().any(|x| x == k && x.is_empty()) {' one_idem_key_counts_once
# SC13 a merged file is merged again (reason: backup_not_once)
sc '    if d.v >= SHAPE {' '    if d.v > SHAPE {' an_older_file_is_merged_once_after_a_backup
# SC14 the backup is not the file (reason: backup_not_the_file)
sc '    crate::fs_plain::write_new(&backup, &bytes).map_err(|_| not_backed_up())?;' '    crate::fs_plain::write_new(&backup, &bytes[..bytes.len() / 2]).map_err(|_| not_backed_up())?;' an_older_file_is_merged_once_after_a_backup
# SC15 merging drops the counts (reason: merged_twice)
sc '            Some(o) => o.count += h.count.max(1),' '            Some(o) => o.count += h.count.max(1) * 0,' an_older_file_is_merged_once_after_a_backup
# SC16 a read on a new folder writes a file (reason: read_wrote_file)
sc '        // nothing kept yet: nothing to merge, and a read writes no file' '        save(dir, &d)?;' an_older_file_is_merged_once_after_a_backup
# SC17 a starred sentence's count is lost when the history is cleared (reason: starred_count_lost)
sc '    let count = before.max(starred) + 1;' '    let count = before.max(starred * 0) + 1;' clearing_keeps_the_starred_counts
# SC18 a favourite starts at 0 though the sentence was sent (reason: fav_count_not_from_history)
sc '        .map_or(0, |h| h.count);' '        .map_or(0, |h| h.count * 0);' clearing_keeps_the_starred_counts
# SC19 a work seat may read the HMAC key (reason: not_denied; afb95 L1)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    crate::chat_keep::KEY_FILE,' '    crate::chat_keep::FILE,' \
  --expect-fail seats::tests::a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder \
  -- cargo test -p aibd --locked --lib seats::tests::a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# SC20 a work seat may read the backups of the file (reason: not_denied; afb95 L2)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    crate::chat_keep::BACKUP_DIR,' '    crate::chat_keep::FILE,' \
  --expect-fail seats::tests::a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder \
  -- cargo test -p aibd --locked --lib seats::tests::a_work_seat_is_read_denied_all_but_the_way_to_its_own_folder
# SC21 (afb95 L1, 9ad07 12-17) clearing all leaves the older texts in the backup
sc '        let backup = clear_backups(dir);' '        let backup = { let _ = clear_backups; "cleared" };' \
   a_clear_leaves_no_old_text_in_the_backup
# SC22 (afb95 L2) a key of the wrong length is used and counting goes on unsaid
sc '        Ok(_) => return Err(KEY_WRONG_LENGTH),' '        Ok(k) => return Ok(k),' \
   a_key_of_the_wrong_length_is_said_and_kept
# SC23 (L2) a key of the wrong length is replaced by aibd
sc '        Ok(_) => return Err(KEY_WRONG_LENGTH),' '        Ok(_) => {}' \
   a_key_of_the_wrong_length_is_said_and_kept
# SC24 (L2) the page's read says counting is on with a key of the wrong length
sc '        Ok(k) if k.len() != 32 => json!({"on": false, "why": KEY_WRONG_LENGTH}),' \
   '        Ok(k) if k.len() != 32 && k.is_empty() => json!({"on": false, "why": KEY_WRONG_LENGTH}),' \
   a_key_of_the_wrong_length_is_said_and_kept
# SC25 (afb95 REVIEW-r45-18992-top M1) clearing follows a linked backup folder
sc '        _ if !crate::fs_plain::is_plain_dir(&folder) => return "not_cleared",' \
   '        _ if !crate::fs_plain::is_plain_dir(&folder) && false => return "not_cleared",' \
   a_linked_backup_folder_is_never_followed
# SC26 (M1) a merge writes its backup through a linked folder
sc '    let folder = crate::fs_plain::dir_in(dir, BACKUP_DIR).map_err(|_| not_backed_up())?;' \
   '    let folder = { std::fs::create_dir_all(dir.join(BACKUP_DIR)).map_err(|_| not_backed_up())?; dir.join(BACKUP_DIR) };' \
   a_linked_backup_folder_is_never_followed
# SC27 (afb95 M2) with the key unreadable the 6th send makes an automatic favourite (reason: auto_fav_without_key)
sc '    let auto_off = h.as_ref().is_none_or(|h| d.auto_off.contains(h));' '    let auto_off = h.as_ref().is_some_and(|h| d.auto_off.contains(h));' no_automatic_favourite_while_the_key_cannot_be_read
echo "knives-sent-count: 全咬"
