#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# DRW1 3e53b L1 (PRE-READ-durable-replace-3e53b-1128): Windows' FlushFileBuffers needs GENERIC_WRITE, so the flush
# opens for writing; a read-only open makes every replace fail. MOVEFILE_WRITE_THROUGH itself has no test that can see
# it (a power cut); it is read in the review.
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
kn() { python3 -I scripts/knife.py crates/aib-sys/src/durable.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-sys --locked --lib "$3" || fail=1; }
# DRW1 the flush opens read-only
kn '    std::fs::OpenOptions::new().write(true).open(p)?.sync_all()' '    std::fs::OpenOptions::new().read(true).open(p)?.sync_all()' durable::tests::a_read_only_open_is_not_what_sync_uses
exit "$fail"
