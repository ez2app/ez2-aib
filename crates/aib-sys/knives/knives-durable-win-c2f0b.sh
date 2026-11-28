#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# DRW1–DRW2 3e53b L1 (PRE-READ-durable-replace-3e53b-1128): Windows' FlushFileBuffers needs GENERIC_WRITE, so the flush
# opens for writing; a read-only open makes every replace fail. MOVEFILE_WRITE_THROUGH itself has no test that can see
# it (a power cut); it is read in the review.
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
kn() { python3 -I scripts/knife.py crates/aib-sys/src/durable.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-sys --locked --lib "$3" || fail=1; }
# DRW1 the flush opens read-only (bites durable::tests::a_read_only_copy_is_flushed_and_put_in_place: FlushFileBuffers refused)
kn '    std::fs::OpenOptions::new().write(true).open(p)' '    std::fs::OpenOptions::new().read(true).open(p)' durable::tests::a_read_only_copy_is_flushed_and_put_in_place
# DRW2 (3e53b code-read L1) the read-only attribute of a copied executable is kept: the write open is refused
kn '    if perm.readonly() {' '    if perm.readonly() && p.as_os_str().is_empty() {' durable::tests::a_read_only_copy_is_flushed_and_put_in_place
exit "$fail"
