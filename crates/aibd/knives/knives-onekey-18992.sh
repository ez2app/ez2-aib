#!/usr/bin/env bash
# aib-knives: os=any
# OK1–OK24 (18992 12-12, PLAN-onekey-per-customer-afb95-1212): a customer's own Ez2 host key is made
# encrypted, its passphrase only sealed; a key that is there is checked (sealed, encrypted, private),
# a plain key behind a failed askpass is thrown away; aib-askpass opens only the seal its key names;
# a sealed key connects by its key alone, post-quantum only; a card names its own customer's key or
# the book is refused; a code takes its customer's own key, the shared key only for a customer
# already on it. Each knife turns its own test red on the reason written after it.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
r() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }

# OK1 made(): a key that opens with no passphrase is kept (RCPT B) — reason: plain_key_kept
r a_key_made_plain_behind_a_failed_askpass_is_thrown_away crates/aibd/src/sealed_key.rs \
  '    if tool.opens_plain(&f.key) {' \
  '    if tool.opens_plain(&f.key) && false {'
# OK2 existing(): a plain key that is there is used — reason: plain_key_used
r a_key_that_is_there_is_checked_not_trusted crates/aibd/src/sealed_key.rs \
  '    let plain = tool.opens_plain(&f.key);' \
  '    let plain = tool.opens_plain(&f.key) && false;'
# OK3 existing(): a key with no seal is used — reason: unsealed_key_used
r a_key_that_is_there_is_checked_not_trusted crates/aibd/src/sealed_key.rs \
  '    if !there(&f.seal) || !private_ok(&f.key) || !private_ok(&f.seal) || plain {' \
  '    if (!there(&f.seal) && false) || !private_ok(&f.key) || !private_ok(&f.seal) || plain {'
# OK4 a seal that does not open again is written anyway — reason: unchecked_seal
r a_seal_that_does_not_open_again_makes_no_key crates/aibd/src/sealed_key.rs \
  '    let back = sealer.unseal(&sealed).map_err(|_| "seal_failed")?;' \
  '    let back = sealer.unseal(&sealed).unwrap_or_else(|_| Zeroizing::new(pass.as_bytes().to_vec()));'
# OK5 a failed key leaves its files behind — reason: left_behind
r a_key_made_plain_behind_a_failed_askpass_is_thrown_away crates/aibd/src/sealed_key.rs \
  '    if line.is_err() {' \
  '    if line.is_err() && false {'
# OK6 a .pub that is not the key's is taken — reason: bad_public_key
r a_seal_that_does_not_open_again_makes_no_key crates/aibd/src/sealed_key.rs \
  '        (Some(a), Some(b)) if a == b => Ok(line.trim_end().to_owned()),' \
  '        (Some(a), Some(b)) if a == b || true => Ok(line.trim_end().to_owned()),'
# OK7 a seal left with no key is not cleared first — reason: old_seal_kept
r a_seal_left_without_its_key_is_made_again crates/aibd/src/sealed_key.rs \
  '    let _ = std::fs::remove_file(&f.seal);' \
  '    let _ = &f.seal;'
# OK8 a customer of another shape gets a key — reason: bad_customer_made
r a_seal_left_without_its_key_is_made_again crates/aibd/src/sealed_key.rs \
  "            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')" \
  "            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')"
# OK9 askpass: a key path outside trusted opens the customer's seal — reason: path_not_checked
r askpass_opens_only_the_seal_its_key_names crates/aibd/src/sealed_key.rs \
  '        if p.parent() != Some(trusted) {' \
  '        if p.parent() != Some(trusted) && false {'
# OK10 askpass: a seal path outside trusted is taken — reason: seal_path_not_checked
r askpass_opens_only_the_seal_its_key_names crates/aibd/src/sealed_key.rs \
  '    if p.parent()? != trusted {' \
  '    if p.parent()? != trusted && false {'
# OK11 askpass: a prompt with no key path and no seal named still answers — reason: no_seal_named
r askpass_opens_only_the_seal_its_key_names crates/aibd/src/sealed_key.rs \
  '    let p = Path::new(env_seal?);' \
  '    let p = &env_seal.map_or_else(|| trusted.join("ez2host-aibtest.seal"), PathBuf::from);'
# OK12 a sealed key stays in batch mode (no askpass asked) — reason: batch_mode_kept
r a_sealed_key_connects_by_its_key_alone_and_post_quantum_only crates/aibd/src/trusted_hosts.rs \
  '    *batch = "BatchMode=no".to_owned();' \
  '    *batch = "BatchMode=yes".to_owned();'
# OK13 a classical key exchange is offered too — reason: classical_exchange_allowed
r a_sealed_key_connects_by_its_key_alone_and_post_quantum_only crates/aibd/src/trusted_hosts.rs \
  '        format!("KexAlgorithms={PQ_KEX}"),' \
  '        format!("KexAlgorithms={PQ_KEX},curve25519-sha256"),'
# OK14 a password may be asked — reason: other_auth
r a_sealed_key_connects_by_its_key_alone_and_post_quantum_only crates/aibd/src/trusted_hosts.rs \
  '        "PasswordAuthentication=no".to_owned(),' \
  '        "PasswordAuthentication=yes".to_owned(),'
# OK15 a card names another customer's key and connects with it — reason: card_key_not_checked
r a_card_names_its_own_customers_key_or_the_book_is_refused crates/aibd/src/ez2_host.rs \
  '        Some(k) if crate::sealed_key::customer_of_key(k) == Some(r.customer.as_str()) => {' \
  '        Some(k) if crate::sealed_key::customer_of_key(k) == Some(r.customer.as_str()) || k != KEY => {'
# OK16 a code for a customer with its own key is taken on another key — reason: own_key_mismatch
r only_this_machines_unexpired_new_code_is_taken crates/aibd/src/ez2_host.rs \
  '            if key_of(&own) != Some(c.key) {' \
  '            if key_of(&own) != Some(c.key) && false {'
# OK17 a new customer is put on the shared key — reason: need_own
r only_this_machines_unexpired_new_code_is_taken crates/aibd/src/ez2_host.rs \
  '            if !have.iter().any(|r| r.customer == c.customer && on_shared(r)) {' \
  '            if !have.iter().any(|r| r.customer == c.customer && on_shared(r)) && false {'
# OK18 a key on another customer's card is taken — reason: other_customer_key
r only_this_machines_unexpired_new_code_is_taken crates/aibd/src/ez2_host.rs \
  '    if have.iter().any(|r| r.customer != c.customer && same_key(r)) {' \
  '    if have.iter().any(|r| r.customer != c.customer && same_key(r)) && false {'
# OK19 a card on its own key connects with the shared key's arguments — reason: sealed_args_not_used
r a_card_on_its_own_key_connects_with_it_or_not_at_all crates/aibd/src/ez2_host.rs \
  '        .and_then(crate::sealed_key::customer_of_key)' \
  '        .and_then(crate::sealed_key::customer_of_key).filter(|_| false)'
# OK20 a card whose seal is gone still runs ssh — reason: unsealed_key_run
r a_card_on_its_own_key_connects_with_it_or_not_at_all crates/aibd/src/ez2_host.rs \
  '    crate::sealed_key::read_seal(&f.seal).map_err(|_| "ez2_key_unsealed")?;' \
  '    let _ = crate::sealed_key::read_seal(&f.seal).map_err(|_| "ez2_key_unsealed");'
# OK21 a sealed key runs with no aib-askpass — reason: run_without_askpass
r a_card_on_its_own_key_connects_with_it_or_not_at_all crates/aibd/src/ez2_host.rs \
  '    let askpass = askpass.ok_or("ez2_askpass_missing")?;' \
  '    let askpass = askpass.unwrap_or_default();'
# OK22 page: a customer code of another shape is sent — reason: ez_bad_customer_not_sent
k apps/web/dist/ws.js \
  '  const ezCustOk = (c) => /^[a-z0-9-]{1,32}$/.test(c);' \
  '  const ezCustOk = (c) => /^[a-z0-9_-]{1,32}$/.test(c);'
# OK23 page: a new machine (no shared key) shows an error on opening — reason: ez_new_machine_asks_for_the_customer
k apps/web/dist/ws.js \
  "if (ezCodeOf(e) !== 'ez2_key_need_own') E.msg = { bad: true, text: ezWhy(e) }; }" \
  "if (ezCodeOf(e) !== 'ez2_key_need_own_x') E.msg = { bad: true, text: ezWhy(e) }; }"
# OK24 page: the customer key is made without the owner — reason: ez_customer_key_asks_the_owner
k apps/web/dist/ws.js \
  "      const fp = ezFp(await fingerAct('ez2_host_key', { customer }));" \
  "      const fp = ezFp(await act('ez2_host_key', { customer }));"
