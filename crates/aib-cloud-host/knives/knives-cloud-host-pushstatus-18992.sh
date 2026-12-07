#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# PS1-PS4 (18992 12-08, aeb5c #944 M): `site-op-status` lets a v2 push / push-undo result's own lines through
# (push_id, overwrite, active, files_*, reload, check), each in its grammar, for a push result only. The
# status-push-*.txt fixtures it writes are what aibd's site_push tests read (knives-site-push-18992.sh SPK15 /
# SPK16 bite that end). Each knife must turn its test red.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# PS1 an undo's reload line filtered out
k site_operation_dispatch.rs '                    ["reload", v] if push => matches!(v, "ok" | "not_ready"),' \
  '                    ["reload", v] if push && false => matches!(v, "ok" | "not_ready"),' \
  site_operation_dispatch::tests::answers_are_the_shared_fixtures_aibd_reads
# PS2 a push's check line filtered out
k site_operation_dispatch.rs '                    ["check", v] if push => matches!(v, "ok" | "restored" | "undone"),' \
  '                    ["check", v] if push && false => matches!(v, "ok" | "restored" | "undone"),' \
  site_operation_dispatch::tests::answers_are_the_shared_fixtures_aibd_reads
# PS3 push lines pass on any result
k site_operation_dispatch.rs '                    .any(|l| matches!(l, "action push" | "action push-undo"));' \
  '                    .any(|l| matches!(l, "action push" | "action push-undo"))
                || true;' \
  site_operation_dispatch::tests::push_lines_pass_for_a_push_result_only
# PS4 a file count out of its grammar passes
k site_operation_dispatch.rs '                        (1..=10).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit())' \
  '                        (1..=10).contains(&v.len()) && (v.bytes().all(|b| b.is_ascii_digit()) || true)' \
  site_operation_dispatch::tests::push_lines_pass_for_a_push_result_only
echo "KNIVES-OK cloud-host-pushstatus 4"
