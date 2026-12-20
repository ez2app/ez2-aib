#!/usr/bin/env bash
# aib-knives: os=any
# BW1–BW7 (9ad07 / b58db 12-16): page_prefs keeps chatbar {fix, line, open}, wx {place, auto} and
# hostbar {open, fix, order, style} in their own shape only; set by the built-in page only (the
# gate reads NAMES, RA11). Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
pp() { python3 -I scripts/knife.py crates/aibd/src/page_prefs.rs "$1" "$2" \
  --expect-fail page_prefs::tests::the_page_rows_take_their_shape_only \
  -- cargo test -p aibd --locked --lib page_prefs::tests::the_page_rows_take_their_shape_only; }
# BW1 an id in both fix and line is taken (red on bad_shape_taken)
pp '        + ids_in(&o["line"], pin_ok, &mut seen, "line")?;' \
   '        + ids_in(&o["line"], pin_ok, &mut std::collections::HashSet::new(), "line")?;'
# BW2 a chatbar over its row is taken (red on bad_shape_taken)
pp '    if n > ROW_MAX {' \
   '    if n > ROW_MAX + 1 {'
# BW3 a value with another key is taken (red on bad_shape_taken)
pp '    if o.len() != keys.len() || !keys.iter().all(|k| o.contains_key(*k)) {' \
   '    if (o.len() != keys.len() && false) || !keys.iter().all(|k| o.contains_key(*k)) {'
# BW4 a city code with a control character is taken (red on bad_shape_taken)
pp '!c.chars().any(char::is_control)' \
   '(!c.chars().any(char::is_control) || true)'
# BW5 another hostbar style is taken (red on bad_shape_taken)
pp '    if !matches!(o["style"].as_str(), Some("v" | "h")) {' \
   '    if !(matches!(o["style"].as_str(), Some("v" | "h")) || o["style"].is_string()) {'
# BW6 a host name with ':' is taken (red on bad_shape_taken)
pp "            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))" \
   "            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b':'))"
# BW7 a hostbar order over its row is taken (red on bad_shape_taken)
pp '    if ids_in(&o["order"], host_ok, &mut Default::default(), "order")? > ROW_MAX {' \
   '    if ids_in(&o["order"], host_ok, &mut Default::default(), "order")? > ROW_MAX + 1 {'
