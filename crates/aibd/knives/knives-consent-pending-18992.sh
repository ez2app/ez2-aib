#!/usr/bin/env bash
# aib-knives: os=macos   # the queue's reader and its e2e are macOS only (the runner is a LaunchAgent)
# CP1–CP5 (9ad07 12-16 C): GET /api/v1/consent/pending gives the owner's confirmed page each
# request waiting for the finger with its whole sheet; a carried pairing, a user folder's page,
# the start-up token are refused; a decided request is not listed. Run from the repo root;
# -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
e2e() { python3 -I scripts/knife.py crates/aibd/src/consent_pending.rs "$1" "$2" \
  --expect-fail the_owners_page_reads_each_waiting_sheet_whole_and_nothing_changes \
  -- cargo test -p aibd --locked --test consent_pending the_owners_page_reads_each_waiting_sheet_whole_and_nothing_changes; }
# CP1 a pairing carried over an update reads it (red on carried)
python3 -I scripts/knife.py crates/aibd/src/consent_pending.rs \
  'page.confirmed && !page.carried && !page.preview && !user_page' \
  'page.confirmed && !page.preview && !user_page && (!page.carried || true)' \
  --expect-fail consent_pending::tests::only_the_owners_page_reads_the_requests_waiting \
  -- cargo test -p aibd --locked --lib consent_pending::tests::only_the_owners_page_reads_the_requests_waiting
# CP2 the handler does not ask whose page it is (red on user_page_reads)
e2e 'if !owner_page(page, user_page) {' 'if !owner_page(page, user_page) && false {'
# CP3 a user folder's page counts as the owner's (red on user_page_reads)
e2e 'let user_page = crate::seat_input::held_as_user_page(page).await;' \
  'let user_page = crate::seat_input::held_as_user_page(page).await && false;'
# CP4 a decided request is listed as waiting (red on ids)
e2e 'if stage == "deciding" && q.done().join(&name).exists() {' \
  'if stage == "deciding" && q.done().join(&name).exists() && false {'
# CP5 the sheet's lint is not given (red on the look test)
python3 -I scripts/knife.py crates/aib-consent/src/prepare.rs \
  'let lint = lint_bytes(&sign.raw, &name, &acks).ok();' \
  'let lint = lint_bytes(&sign.raw, &name, &acks).ok().filter(|_| false);' \
  --expect-fail a_sign_sheet_is_looked_at_without_a_copy \
  -- cargo test -p aib-consent --locked --test prepare a_sign_sheet_is_looked_at_without_a_copy
