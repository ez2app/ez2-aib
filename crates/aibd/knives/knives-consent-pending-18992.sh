#!/usr/bin/env bash
# aib-knives: os=macos   # the queue's reader and its e2e are macOS only (the runner is a LaunchAgent)
# CP1–CP18 (9ad07 12-16 C; CP11–CP15 afb95 N2-a / N2-b; CP16 b58db walk; CP17–CP18 aeb5c M2): GET /api/v1/consent/pending gives the owner's confirmed page each
# request waiting for the finger with its whole sheet; a carried pairing, a user folder's page,
# the start-up token are refused; a decided request is not listed; a request that comes and goes
# is pushed to the owner's page only (consent.pending / consent.done). Run from the repo root;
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
# CP4 a decided request is listed as waiting (red on ids: r3)
e2e '(q.done().join(&name).exists() || q.state_path(rid).exists())' \
  '((q.done().join(&name).exists() && false) || q.state_path(rid).exists())'
# CP9 an approved request that runs is listed as waiting (red on ids: r4)
e2e '(q.done().join(&name).exists() || q.state_path(rid).exists())' \
  '(q.done().join(&name).exists() || (q.state_path(rid).exists() && false))'
# CP5 the sheet's lint is not given (red on the look test)
python3 -I scripts/knife.py crates/aib-consent/src/prepare.rs \
  'let lint = lint_bytes(&sign.raw, &name, &acks).ok();' \
  'let lint = lint_bytes(&sign.raw, &name, &acks).ok().filter(|_| false);' \
  --expect-fail a_sign_sheet_is_looked_at_without_a_copy \
  -- cargo test -p aib-consent --locked --test prepare a_sign_sheet_is_looked_at_without_a_copy
# CP6 (9ad07 12-16) a request that comes is not pushed (red on pending_not_pushed)
e2e '                        let _ = tx().send(n);' '                        let _ = (tx(), n);'
# CP7 another page's stream listens too (red on other_page_listens; its pushes are also stopped by CP11's check)
python3 -I scripts/knife.py crates/aibd/src/events_push.rs \
  '        && crate::consent_pending::pushed_to(&c).await' \
  '        && (crate::consent_pending::pushed_to(&c).await || true)' \
  --expect-fail the_owners_page_reads_each_waiting_sheet_whole_and_nothing_changes \
  -- cargo test -p aibd --locked --test consent_pending the_owners_page_reads_each_waiting_sheet_whole_and_nothing_changes
# CP8 a request that went says not how (red on changes)
python3 -I scripts/knife.py crates/aibd/src/consent_pending.rs \
  '"payload": {"id": id, "how": how(id)}' '"payload": {"id": id, "how": how("")}' \
  --expect-fail consent_pending::tests::each_request_is_told_once_as_it_comes_and_goes \
  -- cargo test -p aibd --locked --lib consent_pending::tests::each_request_is_told_once_as_it_comes_and_goes
# CP10 (001c4 / b58db 12-16) the window's refusal is not told: too_long stays null (red on too_long_not_said)
e2e '} else if let Err(t) = crate::consent_run::window(&l.name, &l.raw) {' \
  '} else if let Err(t) = crate::consent_run::window(&l.name, &l.raw).or(Ok::<String, crate::consent_run::TooLong>(String::new())) {'
# CP11 (afb95 N2-a) the pairing is not asked again before a notice (red on revoked_page_pushed)
python3 -I scripts/knife.py crates/aibd/src/events_push.rs \
  'if !crate::consent_pending::still_pushed_to(&c, pairing.as_deref()).await {' \
  'if !crate::consent_pending::still_pushed_to(&c, pairing.as_deref()).await && false {' \
  --expect-fail the_owners_page_reads_each_waiting_sheet_whole_and_nothing_changes \
  -- cargo test -p aibd --locked --test consent_pending the_owners_page_reads_each_waiting_sheet_whole_and_nothing_changes
# CP12 (afb95 N2-a) a pairing gone is taken as it was when the stream opened (red on revoked_page_pushed)
e2e 'let Some(now) = pairing.and_then(|p| p.access_digest(was.digest)) else {' \
  'let Some(now) = pairing.and_then(|p| p.access_digest(was.digest)).or(Some(*was)) else {'
# CP13 (afb95 N2-b) an id already told is not told again when its stamp changes
python3 -I scripts/knife.py crates/aibd/src/consent_pending.rs \
  '.filter(|(id, s)| before.get(*id) != Some(*s))' \
  '.filter(|(id, s)| !before.contains_key(*id) && before.get(*id) != Some(*s))' \
  --expect-fail consent_pending::tests::each_request_is_told_once_as_it_comes_and_goes \
  -- cargo test -p aibd --locked --lib consent_pending::tests::each_request_is_told_once_as_it_comes_and_goes
# CP14 (afb95 N2-b) a sheet edited in place is not seen (red on edited_sheet_not_pushed)
e2e '.and_then(|s| std::fs::metadata(s).ok())' '.and_then(|s| std::fs::metadata(s).ok().filter(|_| false))'
# CP15 (afb95 N2-b) a move from queued to deciding is not seen (red on stage_change_not_pushed)
e2e 'format!("{stage}|{req}|{sheet}")' 'format!("{}|{req}|{sheet}", &stage[..0])'
# CP16 (b58db 12-16 walk) a 2.0 seat id is not read as who sent it (red on seat_id_not_read)
e2e '        (hex.len() == 16' '        (hex.len() == 17'
# CP17 (b58db / aeb5c M2) what a request that is no sheet asks is not said (red on cmd_not_said)
e2e 'Some(request::display_cmd(&words))' 'Some(request::display_cmd(&words[..0]))'
# CP18 (b58db / aeb5c M2) why one is not classified is not said (red on kind_why_not_said)
e2e 'let kind_why = classified.err();' 'let kind_why = classified.err().filter(|_| false);'
