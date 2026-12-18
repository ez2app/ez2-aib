#!/usr/bin/env bash
# aib-knives: os=any
# RZ1–RZ14, RZ16, RZ19 (r46 18992, DESIGN-conversation-reset-18992-1218 r5; the person 12-18 via 9ad07
# 「要確認之前有交接單，才清」; afb95 REVIEW-r46-gems-slash-reset Appendix 5): a /clear (/reset,
# /new) typed to a claude seat never reaches the CLI: alone and with the seat's own fresh handoff
# it is aibd's own clear, otherwise refused before anything is written; words after it refused;
# a codex seat's /new typed as it is; claude's reset line journaled only, nothing of aibd's after
# it; a seat's line naming itself aibd's never stored. Each rule, broken, turns its test red.
# os=any (9ad07 12-18): the lib tests and the refusals (tests/seat_clear_typed_refused.rs) run on
# every platform; the clear itself, its retry and the card refusal are unix only
# (knives-clear-seen-e2e-18992.sh, RZ15, RZ17, RZ18). Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
C=crates/aibd/src/clear_seen.rs
O=crates/aibd/src/session_output.rs
I=crates/aibd/src/seat_input.rs
S=crates/aibd/src/seat_clear.rs
# the test names written out: the knife contract reads only $1..$9
ty_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail clear_seen::tests::a_typed_clear_is_told_alone_or_with_words \
  -- cargo test -p aibd --locked --lib clear_seen::tests::a_typed_clear_is_told_alone_or_with_words; }
rs_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail clear_seen::tests::a_reset_line_is_claudes_whole_line_only \
  -- cargo test -p aibd --locked --lib clear_seen::tests::a_reset_line_is_claudes_whole_line_only; }
fg_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail clear_seen::tests::a_seats_line_naming_itself_aibds_is_told \
  -- cargo test -p aibd --locked --lib clear_seen::tests::a_seats_line_naming_itself_aibds_is_told; }
ou_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail session_output::tests::a_seats_aibd_line_is_never_kept_and_a_reset_gets_nothing_of_aibds \
  -- cargo test -p aibd --locked --lib session_output::tests::a_seats_aibd_line_is_never_kept_and_a_reset_gets_nothing_of_aibds; }
rf_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_typed_clear_with_no_handoff_or_with_words_is_refused_and_not_typed \
  -- cargo test -p aibd --locked --test seat_clear_typed_refused a_typed_clear_with_no_handoff_or_with_words_is_refused_and_not_typed; }
ca_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail seat_clear::tests::a_card_answer_is_never_a_clear \
  -- cargo test -p aibd --locked --lib seat_clear::tests::a_card_answer_is_never_a_clear; }
cx_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_codex_seats_new_is_typed_as_it_is \
  -- cargo test -p aibd --locked --test seat_clear_typed_refused a_codex_seats_new_is_typed_as_it_is; }
# RZ1 /reset is not a clear (reason: clear_not_seen)
ty_ "$C" 'pub const CLEAR_NAMES: [&str; 3] = ["clear", "reset", "new"];' 'pub const CLEAR_NAMES: [&str; 2] = ["clear", "new"];'
# RZ2 /CLEAR in capitals is not a clear (reason: clear_not_seen)
ty_ "$C" '    if !CLEAR_NAMES.iter().any(|n| n.eq_ignore_ascii_case(name)) {' '    if !CLEAR_NAMES.iter().any(|n| *n == name) {'
# RZ3 (afb95 R7) words after a clear are not told (reason: words_not_seen)
ty_ "$C" '        Some(rest) if !rest.is_empty() => Typed::WithWords,' '        Some(rest) if !rest.is_empty() && rest.is_empty() => Typed::WithWords,'
# RZ4 a longer name is taken for a clear (reason: other_text_seen)
ty_ "$C" '    if !CLEAR_NAMES.iter().any(|n| n.eq_ignore_ascii_case(name)) {' '    if !CLEAR_NAMES.iter().any(|n| name.to_ascii_lowercase().starts_with(n)) {'
# RZ5 a cut reset line is read (reason: cut_reset_read)
rs_ "$C" '    if cut || line.first() != Some(&b'"'"'{'"'"') {' '    if (cut && line.is_empty()) || line.first() != Some(&b'"'"'{'"'"') {'
# RZ6 a reset of another trigger is read (reason: other_trigger_read)
rs_ "$C" '    v["type"] == "conversation_reset" && v["trigger"] == "clear"' '    v["type"] == "conversation_reset" && (v["trigger"] == "clear" || v["trigger"].is_string())'
# RZ7 (afb95 R4 / R5) a whole line naming itself aibd's is kept (reason: forged_kept)
fg_ "$C" '        return v["type"].as_str().is_some_and(|k| k.starts_with(OURS));' '        return v["type"].as_str().is_some_and(|k| k.starts_with(OURS) && k.is_empty());'
# RZ8 a cut line naming itself aibd's is kept (reason: forged_kept)
fg_ "$C" '    head.starts_with(&format!("{{\"type\":\"{OURS}"))' '    head.starts_with(&format!("{{\"type\":\"{OURS}")) && head.is_empty()'
# RZ9 a line saying aibd_ anywhere is dropped (reason: own_line_dropped)
fg_ "$C" '        return v["type"].as_str().is_some_and(|k| k.starts_with(OURS));' '        return v.to_string().contains(OURS);'
# RZ10 (afb95 Appendix 3: never stored) the output keeps a seat's aibd line (reason: forged_stored)
ou_ "$O" '        if crate::clear_seen::forged(without_eol(raw)) {' '        if crate::clear_seen::forged(without_eol(raw)) && raw.is_empty() {'
# RZ11 (afb95 R8) a reset gets a line of aibd's on the page (reason: note_after_reset)
ou_ "$O" $'            if let Some(seat) = crate::usage::board().seat_of(&self.session) {\n                crate::clear_seen::journal(&self.store, &seat);' $'            if let Some(seat) = crate::usage::board().seat_of(&self.session) {\n                let _ = self.keep(&mut self.st.lock().unwrap_or_else(|e| e.into_inner()), "stdout", br#"{"type":"aibd_note","note":"clear_elsewhere"}"#, false, None);\n                crate::clear_seen::journal(&self.store, &seat);'
# RZ12 (afb95 R7) words after /clear are dropped and the clear runs (reason: cleared_with_words)
rf_ "$I" '        match crate::clear_seen::typed_clear(text) {' '        match crate::clear_seen::typed_clear(text.split_whitespace().next().unwrap_or(text)) {'
# RZ13 (fail closed) a refused clear is typed into the seat (reason: clear_typed_into_seat)
rf_ "$I" $'            crate::clear_seen::Typed::Alone => {\n                // boxed: the clear types aibd\'s own first line through this fn again (E0733)\n                return Err(Box::new(\n                    Box::pin(crate::seat_clear::typed(st, page, seat_id, meta.mode.as_deref()))\n                        .await,\n                ));\n            }' $'            crate::clear_seen::Typed::Alone => {\n                // boxed: the clear types aibd\'s own first line through this fn again (E0733)\n                let r = Box::pin(crate::seat_clear::typed(st, page, seat_id, meta.mode.as_deref())).await;\n                if r.status().is_success() {\n                    return Err(Box::new(r));\n                }\n            }'
# RZ14 a refusal for want of a handoff gives no hint (reason: no_hint)
rf_ "$S" '        v["hint"] = json!("handoff_first");' '        v["hint"] = json!("handoff");'
# RZ16 (afb95 N3) a codex seat's /new is taken for a clear (reason: codex_new_taken)
cx_ "$I" '    if meta.provider == "claude" {' '    if meta.provider != "agy" {'
# RZ19 (afb95 Appendix 7, N4) a card answered with /new is typed as words (reason: card_clear_taken)
ca_ "$S" '    match crate::clear_seen::typed_clear(text) {' '    match crate::clear_seen::typed_clear(&text.replace("/new", "")) {'
