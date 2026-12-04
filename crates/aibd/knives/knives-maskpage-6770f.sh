#!/usr/bin/env bash
# aib-knives: job=rust
# MP1-MP6 (6770f 12-04, ebab8 20:43 第 3 項): the page's host-information mask cell. aibd takes the gate's `mask` lines once
# per row, codes of its own alphabet only; the page draws ✅ / ❌ reason / ⏳, red past 600 s, alerts on ❌ and stale, and
# sends a desktop notification only when the tab is hidden and leave was given before. Each knife must turn its test red.
# Run from the repo root.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
ak() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" \
  --expect-fail "ez2_host::tests::the_mask_line_gives_each_row_its_verdict_and_age" \
  -- cargo test -p aibd --locked --lib "ez2_host::tests::the_mask_line_gives_each_row_its_verdict_and_age" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ez2_host.rs: $1" >&2; }; }
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# MP1 a fail code out of its alphabet is taken (the gate's word reaches the page as is)
ak '            ["mask", d, "fail", code, age] if code_ok(code) && age_ok(age) => (' \
   '            ["mask", d, "fail", code, age] if (code_ok(code) || true) && age_ok(age) => (' 
# MP2 a second mask line for the same site overwrites the first
ak '            .find(|r| r["domain"] == d && r.get("mask").is_none())' \
   '            .find(|r| r["domain"] == d)'
# MP3 a mask the host has not measured for over 10 minutes is shown as its last verdict
k 'stale: age === null || age > EZ_MASK_STALE };' 'stale: false && (age === null || age > EZ_MASK_STALE) };'
# MP4 the desktop notification is sent while the page is in view
k 'if (a.desk && typeof document !== '"'"'undefined'"'"' && document.hidden && ' 'if (a.desk && '
# MP5 a code that is not the host's own word is drawn
k 'code = typeof m.code === '"'"'string'"'"' && /^[a-z_]{1,24}$/.test(m.code) ? m.code : '"'"''"'"';' 'code = typeof m.code === '"'"'string'"'"' ? m.code : '"'"''"'"';'
# MP6 a mask that is off or stale raises no alert
k '        if (!d || !m || m.state === '"'"'none'"'"') continue;' '        if (true) continue;'
if [ -n "$KNIFE_MISS" ]; then echo "knives-maskpage-6770f: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-maskpage-6770f: 全咬"
