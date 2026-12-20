#!/usr/bin/env bash
# aib-knives: os=unix   # the read's own test is in tests/session_output.rs (cfg(unix): the say fixture)
# BY1–BY11 (18992 12-15; R2, b58db / Andy ⌘R via 9ad07, DESIGN-r2-output-bytes-18992-1215): a
# session's output read with max_bytes gives what fits, newest first backwards and oldest first
# forwards, at least one; its cursors go on from what was given; a line past the most is cut at a
# character's start and says so; without max_bytes the read is as before; out of range ⇒ 400.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
S=crates/aibd/src/sessions.rs
W=crates/aibd/src/workspace.rs
# the test names written out: the knife contract reads only $1..$9
fit_() { python3 -I scripts/knife.py crates/aibd/src/sessions.rs "$1" "$2" \
  --expect-fail sessions::tests::an_output_read_gives_only_what_fits_in_its_bytes \
  -- cargo test -p aibd --locked --lib sessions::tests::an_output_read_gives_only_what_fits_in_its_bytes; }
read_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail an_output_read_with_max_bytes_gives_what_fits_and_goes_on_from_there \
  -- cargo test -p aibd --locked --test session_output an_output_read_with_max_bytes_gives_what_fits_and_goes_on_from_there; }
# BY1 a line cut in the middle of a character (reason: cut_mid_char, a panic)
fit_ '    while !line.is_char_boundary(at) {' '    while !line.is_char_boundary(at) && false {'
# BY2 none given when the first alone is over (reason: none_given)
fit_ '        if take > 0 && used.saturating_add(size) > max {' '        if (take > 0 || max > 0) && used.saturating_add(size) > max {'
# BY3 backwards keeps the oldest (reason: newest_not_kept)
fit_ '        *items = items.split_off(left);' '        items.truncate(take + left - left);'
# BY4 forwards keeps the newest (reason: oldest_not_kept)
fit_ '        items.truncate(take);' '        *items = items.split_off(left + take - take);'
# BY5 a line past OUTPUT_LINE_MAX given (reason: line_past_its_most)
fit_ '    let line_max = max.min(OUTPUT_LINE_MAX);' '    let line_max = max.max(OUTPUT_LINE_MAX - OUTPUT_LINE_MAX);'
# BY6 a cut line not said so (reason: cut_not_said)
fit_ '    p.insert("truncated".into(), serde_json::Value::Bool(true));' '    p.insert("truncated".into(), serde_json::Value::Bool(false));'
# BY7 the bytes miscounted, more given than fit (reason: bytes_miscounted)
fit_ '        used = used.saturating_add(size);' '        used = used.saturating_add(size / 2);'
# BY8 an after= read that stopped short says nothing more (reason: walking forwards stops short)
read_ crates/aibd/src/sessions.rs '                (m, used, left && forward)' '                (m, used, left && forward && false)'
# BY9 a read without max_bytes cut all the same (reason: plain_read_changed)
read_ crates/aibd/src/sessions.rs '            let fit = q.max_bytes.map(|m| {' '            let fit = q.max_bytes.or(Some(1024)).map(|m| {'
# BY10 max_bytes out of range taken (reason: range_not_checked)
read_ crates/aibd/src/sessions.rs '    if q.max_bytes.is_some_and(|m| !OUTPUT_MAX_BYTES.contains(&m)) {' '    if q.max_bytes.is_some_and(|m| !OUTPUT_MAX_BYTES.contains(&m)) && false {'
# BY11 the version does not say it (reason: not_said_in_version)
read_ crates/aibd/src/workspace.rs '            "output_max_bytes": true,' '            "output_max_bytes": false,'
