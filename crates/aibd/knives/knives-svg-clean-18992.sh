#!/usr/bin/env bash
# aib-knives: os=any
# VG1–VG15 (9ad07 DESIGN-r40-ai-slots §9, 12-16): the slot icons' SVG cleaner keeps an icon only
# as it writes it: no script, no on…, no foreignObject, no link out, no @import, no DOCTYPE, SMIL
# on a listed attribute only; the still copy does not move. Run from the repo root; -eo pipefail
# like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sv() { python3 -I scripts/knife.py crates/aibd/src/svg_clean.rs "$1" "$2" \
  --expect-fail "svg_clean::tests::$3" \
  -- cargo test -p aibd --locked --lib "svg_clean::tests::$3"; }
# VG1 a script is kept (red on kept script)
sv '    if !ELEMENTS.contains(&name) || name == "svg" {' \
   '    if !(ELEMENTS.contains(&name) || name == "script") || name == "svg" {' \
   what_runs_or_loads_is_taken_out
# VG2 an on… attribute is kept (red on kept onclick)
sv '        let ok = ATTRS.contains(&k.as_str())' \
   '        let ok = (ATTRS.contains(&k.as_str()) || k.starts_with("on"))' \
   what_runs_or_loads_is_taken_out
# VG3 a foreignObject is kept (red on kept foreign)
sv '    if !ELEMENTS.contains(&name) || name == "svg" {' \
   '    if !(ELEMENTS.contains(&name) || name == "foreignObject") || name == "svg" {' \
   what_runs_or_loads_is_taken_out
# VG4 an href out is kept (red on kept use)
sv '                "href" | "xlink:href" => id_ref(v),' \
   '                "href" | "xlink:href" => id_ref(v) || v.starts_with("http"),' \
   what_runs_or_loads_is_taken_out
# VG5 an @import is kept (red on kept import_bare)
sv '        if !(at.starts_with("keyframes")' \
   '        if !(at.starts_with("keyframes") || at.starts_with("import")' \
   what_runs_or_loads_is_taken_out
# VG6 a javascript: value is kept (red on kept js_value)
sv '    !["javascript:", "vbscript:", "data:"]' \
   '    !["vbscript:", "data:"]' \
   what_runs_or_loads_is_taken_out
# VG7 a url() out is kept (red on kept url_attr)
sv "        after.starts_with('#')" \
   "        after.starts_with('#') || after.starts_with(\"http\")" \
   what_runs_or_loads_is_taken_out
# VG8 SMIL changes an href (red on kept animate_xlink)
sv '            Some((_, v)) => ANIMATED.contains(&v.as_str()),' \
   '            Some((_, v)) => ANIMATED.contains(&v.as_str()) || v.ends_with("href"),' \
   what_runs_or_loads_is_taken_out
# VG9 a DOCTYPE is read on (red on not_refused xxe)
sv '            } else if r.starts_with("<!") {' \
   '            } else if r.starts_with("<!") && false {' \
   what_cannot_be_read_is_refused_with_its_reason
# VG10 an xml-stylesheet is taken for the declaration (red on not_refused stylesheet)
sv "                    && r[5..].starts_with([' ', '\\t', '\\r', '\\n'])" \
   "                    && (r[5..].starts_with([' ', '\\t', '\\r', '\\n']) || true)" \
   what_cannot_be_read_is_refused_with_its_reason
# VG11 the still copy keeps SMIL (red on still_moves)
sv '        if still {' \
   '        if still && false {' \
   the_still_copy_does_not_move
# VG12 the still copy keeps @keyframes (red on still_moves)
sv '        let css = if still { without_motion(&css) } else { css };' \
   '        let css = if still && false { without_motion(&css) } else { css };' \
   the_still_copy_does_not_move
# VG13 (9ad07 12-16 (1)) a SMIL value is not read for url() / javascript: (red on kept smil_to_url)
sv '            && value_ok(v)' \
   '            && (value_ok(v) || matches!(k.as_str(), "values" | "from" | "to" | "by"))' \
   what_runs_or_loads_is_taken_out
# VG14 (aeb5c 12-16 L1) the still copy keeps `animation/**/:` (red on still_moves)
sv '        let css = without_comments(&css);' \
   '        let css = if css.is_empty() { without_comments(&css) } else { css };' \
   the_still_copy_does_not_move
# VG15 (aeb5c 12-16 M) the CSS is checked with its comments in, so `ur/**/l(` passes (red on kept url_split)
sv '        let css = without_comments(&css);' \
   '        let css = if css.is_empty() { without_comments(&css) } else { css };' \
   what_runs_or_loads_is_taken_out
