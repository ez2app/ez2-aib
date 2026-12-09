#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knives: job=rust
# MP1-MP11 (6770f 12-04, ebab8 20:43 第 3 項; MP7-MP11 f163c / 3e53b faabe75b80 M1 / N1 / L1): the page's host-information mask cell. aibd takes the gate's `mask` lines once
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
# MP11 a mask line past 80 is cut: a 47-letter domain with a 9-digit age loses its age (f163c faabe75b80 N2)
ak '    "mask ",' '    "mask-",'
# MP3 a mask the host has not measured for over 10 minutes is shown as its last verdict
k 'stale: age === null || age > EZ_MASK_STALE };' 'stale: false && (age === null || age > EZ_MASK_STALE) };'
# MP4 the desktop notification is sent while the page is in view
k 'if (a.desk && typeof document !== '"'"'undefined'"'"' && document.hidden && ' 'if (a.desk && '
# MP5 a code that is not the host's own word is drawn
k 'code = typeof m.code === '"'"'string'"'"' && /^[a-z_]{1,24}$/.test(m.code) ? m.code : '"'"''"'"';' 'code = typeof m.code === '"'"'string'"'"' ? m.code : '"'"''"'"';'
# MP6 a mask that is off or stale raises no alert
k '        if (!d || !m || m.state === '"'"'none'"'"') continue;' '        if (true) continue;'
# MP7 a book the host cannot read is drawn grey (f163c / 3e53b faabe75b80 M1)
k 'm.state === '"'"'unread'"'"' || m.stale || m.state === '"'"'fail'"'"' ? '"'"'bad'"'"' :' 'm.stale || m.state === '"'"'fail'"'"' ? '"'"'bad'"'"' :'
# MP8 a row of the owner's list without a mask line draws no cell (the gate stopped giving it)
k 'return m || (own && x && x.unreadable !== true' 'return m || (false && own && x && x.unreadable !== true'
# MP9 a site masked again keeps its known-alerts: the next failure stays silent (f163c N1 / 3e53b L1)
k 'else if (m.state === '"'"'ok'"'"' && !m.stale) ezMaskForget(h.id, d);' 'else if (m.state === '"'"'ok'"'"' && !m.stale) void ezMaskForget;'
# MP10 an unread book raises no alert
k 'if (m.state === '"'"'unread'"'"') out.push({ id: `ez:${h.id}:mask:${d}:unread`' 'if (m.state === '"'"'unread'"'"') [].push({ id: `ez:${h.id}:mask:${d}:unread`'
if [ -n "$KNIFE_MISS" ]; then echo "knives-maskpage-6770f: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-maskpage-6770f: 全咬"
