#!/usr/bin/env bash
# aib-knives: os=any
# WQ1–WQ2 (18992 12-15; 9ad07 12-15 ⑪, found by 001c4): pending_write answers the whole path of
# what it wrote, the path seat_handoff takes as the seat's own, and the act gives that answer.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/seat_pending.rs
# the test names written out: the knife contract reads only $1..$9
path_() { python3 -I scripts/knife.py crates/aibd/src/seat_pending.rs "$1" "$2" \
  --expect-fail seat_pending::tests::a_write_answers_the_whole_path_seat_handoff_takes \
  -- cargo test -p aibd --locked --lib seat_pending::tests::a_write_answers_the_whole_path_seat_handoff_takes; }
# WQ1 the name only, not the whole path (reason: no_whole_path)
path_ '    json!({"file": file, "path": root.join(file).to_str(), "bytes": bytes, "sha256": sha})' '    json!({"file": file, "path": root.join(file).file_name().and_then(|n| n.to_str()), "bytes": bytes, "sha256": sha})'
# WQ2 the act answers without the path (reason: act_without_path)
path_ '    Json(written(&answer_root, &file, text.len(), &sha)).into_response()' '    Json(json!({"file": file, "bytes": text.len(), "sha256": sha, "x": written(&answer_root, &file, 0, "")["file"]})).into_response()'
