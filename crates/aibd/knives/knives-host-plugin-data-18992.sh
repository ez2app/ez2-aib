#!/usr/bin/env bash
# aib-knives: os=unix
# HZ11–HZ12 (18992 12-15; 9ad07 12-15): 「AIB 主機」's stream is read by the built-in page on this
# computer only; a seat's token and a user folder page get 403. os=unix: the test is cfg(unix)
# (the seat harness).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
H=crates/aibd/src/host_plugin.rs
# the test names written out: the knife contract reads only $1..$9
dt() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_host_stream_is_read_by_the_built_in_page_only \
  -- cargo test -p aibd --locked --test host_plugin_data the_host_stream_is_read_by_the_built_in_page_only; }
# HZ11 a user folder page reads the stream (reason: user_page_reads)
dt crates/aibd/src/host_plugin.rs '        Caller::Page(p) => !crate::seat_input::held_as_user_page(p).await,' '        Caller::Page(p) => !crate::seat_input::held_as_user_page(p).await || true,'
# HZ12 a seat's token reaches the plugin routes (reason: seat_reads: the handler's own word, not the guard's)
dt crates/aibd/src/guard.rs '            || (path == ACT && *req.method() == Method::POST);' '            || (path == ACT && *req.method() == Method::POST) || path.starts_with("/api/v1/plugins/");'
echo "knives-host-plugin-data: 全咬"
