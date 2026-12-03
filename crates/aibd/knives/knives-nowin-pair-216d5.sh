#!/usr/bin/env bash
# aib-knives: os=unix
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
page() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
page '    await submitPair(PREFILL, true, null);' '    if (false) await submitPair(PREFILL, true, null);'
page "      if (status.state === 'confirmed' || status.state === 'awaiting_confirmation') return;" \
  "      if (status.state === 'awaiting_confirmation') return; if (status.state === 'confirmed') status.state = 'revoked';"
page "      const status = await get('/api/v1/pair/status');" \
  "      const status = saved ? { state: 'confirmed' } : await get('/api/v1/pair/status');"
python3 -I scripts/knife.py crates/aibd/src/ctl.rs \
  '        if ran_out && shortcut {' '        if ran_out && shortcut && false {' \
  --expect-fail shortcut_stops_after_its_first_unredeemed_code \
  -- cargo test -p aibd --locked --bin aibd shortcut_stops_after_its_first_unredeemed_code
python3 -I scripts/knife.py crates/aibd/src/pairing.rs \
  '.is_some_and(|value| bool::from(value.ct_eq(&digest)))' \
  '.is_some_and(|value| true | bool::from(value.ct_eq(&digest)))' \
  --expect-fail pairing::tests::touch_failure_only_belongs_to_the_revoked_credential \
  -- cargo test -p aibd --locked --lib pairing::tests::touch_failure_only_belongs_to_the_revoked_credential
python3 -I scripts/knife.py crates/aibd/src/pairing.rs \
  '                pair.touch_failure = Some(reason);' \
  '                pair.touch_failure = if false { Some(reason) } else { None };' \
  --expect-fail pairing::tests::touch_failure_only_belongs_to_the_revoked_credential \
  -- cargo test -p aibd --locked --lib pairing::tests::touch_failure_only_belongs_to_the_revoked_credential
echo "KNIVES-OK nowin-pair 6"
