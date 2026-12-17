#!/usr/bin/env bash
# aib-knives: os=any
# KM1–KM4 (18992 12-18; 9ad07 q_00d1ec79 CPU design 2, condition b): a read of the message
# library the slots list keeps (waiting mail, the 1.x open letters) is read again only when
# the library changed: this process's write, another connection's write (the write-ahead
# log), another key. Each, broken, turns its test red and still builds under -D warnings.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
km() { python3 -I scripts/knife.py crates/aibd/src/contacts.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test kept_mail_reads "$3"; }
# KM1 a kept read is never used again (reason: unchanged_library_reread)
km '            if *m == mark && *k == key && at.elapsed() < KEEP_FACTS {' \
   '            if *m == mark && *k == key && at.elapsed() < KEEP_FACTS && self.reads() == 0 {' \
   a_kept_read_is_read_again_only_when_the_library_changed
# KM2 this process's write does not count (reason: own_write_missed)
km '            if *m == mark && *k == key && at.elapsed() < KEEP_FACTS {' \
   '            if (*m == mark || mark.writes > 0) && *k == key && at.elapsed() < KEEP_FACTS {' \
   a_kept_read_is_read_again_only_when_the_library_changed
# KM3 another key gets the kept read (reason: other_key_kept)
km '            if *m == mark && *k == key && at.elapsed() < KEEP_FACTS {' \
   '            if *m == mark && (*k == key || true) && at.elapsed() < KEEP_FACTS {' \
   a_kept_read_is_read_again_only_when_the_library_changed
# KM4 another process's write in the write-ahead log does not count (reason: other_process_write_missed)
km '            wal: meta(Path::new(&wal)),' '            wal: meta(Path::new(&wal)).filter(|_| false),' \
   a_kept_read_is_read_again_only_when_the_library_changed
echo "knives-kept-mail: 全咬"
