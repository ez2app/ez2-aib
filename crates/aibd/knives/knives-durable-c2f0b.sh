#!/usr/bin/env bash
# aib-knives: os=unix
# DR1–DR10 安裝 / 更新 / 紀錄檔換上新檔耐斷電(DESIGN-durable-replace-c2f0b-1128 r1;3e53b
# PRE-READ-durable-replace-3e53b-1128 0/0/1/2):先把暫存檔寫進磁碟、再換名、再把資料夾寫進磁碟;
# 執行檔核雜湊前先寫進磁碟。Windows 的 WRITE_THROUGH 旗標與唯讀開檔在 knives-durable-win-c2f0b.sh。
# Every knife keeps the code warning-free (RUSTFLAGS -D warnings): it still uses each name, with a wrong value.
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
ds() { python3 -I scripts/knife.py crates/aib-sys/src/durable.rs "$1" "$2" --expect-fail "durable::tests::$3" \
        -- cargo test -p aib-sys --locked --lib "durable::tests::$3" || fail=1; }
pg() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "platform::tests::files_put_in_place_are_flushed_and_renamed_durably" \
        -- cargo test -p aibd --locked --lib "platform::tests::files_put_in_place_are_flushed_and_renamed_durably" || fail=1; }
# DR1 replace renames a temp file that was never flushed
ds '    sync_file(tmp)?;' '    let _ = sync_file;' replace_puts_the_new_bytes_in_place_and_the_temp_is_gone
# DR2 the folder is not flushed after the rename
ds '        dir_sync: sync_parent(dst).err(),' '        dir_sync: Some(dst).filter(|_| false).and_then(|d| sync_parent(d).err()),' rename_keeps_the_bytes_and_flushes_the_folder
# DR3 the LaunchAgent plist goes back to a plain rename
pg crates/aibd/src/install.rs '    crate::platform::replace_file(&tmp, p).inspect_err(|_| {' '    std::fs::rename(&tmp, p).inspect_err(|_| {'
# DR4 install's copied aibd is hashed before it is flushed
pg crates/aibd/src/install.rs '        if let Err(e) = crate::platform::sync_file(&tmp) {' '        if let Err(e) = crate::platform::sync_file(&tmp.with_extension("tmp")) {'
# DR5 update's new build is renamed in with a plain rename
pg crates/aibd/src/install/update.rs '    crate::platform::replace_file(&tmp, exe).map_err(|e| {' '    std::fs::rename(&tmp, exe).map_err(|e| {'
# DR6 write_private_file (install record, passphrase record, pairing files) goes back to a plain rename
pg crates/aibd/src/platform/mod.rs '    replace_file(&tmp, p)' '    std::fs::rename(&tmp, p)'
# DR7 Windows setup's copy is not flushed
pg crates/aibd/src/ctl.rs $'        // the copy on the disk before setup hashes it again and renames it in\n        w.sync_all()' $'        // the copy on the disk before setup hashes it again and renames it in\n        w.flush()'
# DR7b (08de5 12-03 no-window starter) the starter setup writes out is not flushed
pg crates/aibd/src/ctl.rs $'        // on the disk before setup hashes it again and renames it in\n        w.sync_all()' $'        // on the disk before setup hashes it again and renames it in\n        w.flush()'
# DR8 Windows setup's rename is a plain rename
pg crates/aibd/src/ctl.rs '        crate::platform::rename_file(from, to).map_err(|e| e.to_string())' '        std::fs::rename(from, to).map_err(|e| e.to_string())'
# DR9 update's new build is hashed before it is flushed
pg crates/aibd/src/install/update.rs '    if let Err(e) = crate::platform::sync_file(&tmp) {' '    if let Err(e) = crate::platform::sync_file(&tmp.with_extension("tmp")) {'
# DR10 (3e53b code-read L1) Unix opens the temp file for writing: a copy of a 0555 executable is refused
ds '    std::fs::File::open(p)' '    std::fs::OpenOptions::new().write(true).open(p)' a_read_only_copy_is_flushed_and_put_in_place
exit "$fail"
