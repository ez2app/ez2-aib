#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SO1-SO22 (001c4 12-10, DESIGN-gate-signed-ops r7): a key added or taken away, a login, what is done about a person
# let in by ssh and the stopping of another computer are what the
# owner signed, line by line, with a prefix of their own; root looks at all of it again, once a plan.
# Each knife must turn its own test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "signedrun::tests::$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "signedrun::tests::$4"; }
# SO1 an older signature carries one out
k site_operation_proof.rs 'const PREFIX_V3: &str = "ez2-site-op-v3";' 'const PREFIX_V3: &str = "ez2-site-op-v2"; // knife' \
  an_older_prefix_signs_none_of_them
# SO2 root does not ask for the signature
k signedrun.rs '    proof::verify(&plan, &customer, &serial, when, &owner, None, &der).map_err(|_| "forbidden")?;' \
  '    let _ = proof::verify(&plan, &customer, &serial, when, &owner, None, &der).map_err(|_| "forbidden"); // knife' \
  every_line_is_what_was_signed
# SO3 another key goes in under the signed fingerprint
k signedplan.rs '            .filter(|k| crate::gate::fingerprint(&k.blob) == self.get("fingerprint"))' \
  '            .filter(|k| crate::gate::fingerprint(&k.blob).len() == self.get("fingerprint").len()) // knife' \
  the_key_is_the_one_its_fingerprint_names
# SO4 a word that is not known opens the others
k signedplan.rs '        let known = t.lines().all(|l| OPENS.contains(&l));' \
  '        let known = t.lines().all(|l| OPENS.contains(&l)) || true; // knife' \
  only_keeping_out_is_open_without_the_files
# SO5 root does not ask whether the customer has it
k signedrun.rs '    if !signedplan::open_for(worker::op_place(at), &customer, &p.action) {' \
  '    if !signedplan::open_for(worker::op_place(at), &customer, &p.action) && false { // knife' \
  only_keeping_out_is_open_without_the_files
# SO6 taking a key away waits for the writing switch
k signedplan.rs '    if !d::store_ok(at) || (!closes(action) && !d::enabled(at)) {' \
  '    if !d::store_ok(at) || (!action.is_empty() && !d::enabled(at)) { // knife' \
  only_keeping_out_is_open_without_the_files
# SO7 the person read one site and signed for another
k signedrun.rs '        if row.domain != domain && p.action != signedplan::USER_STOP {' \
  '        if row.domain != domain && p.action != signedplan::USER_STOP && false { // knife' \
  the_domain_is_the_sites
# SO8 one signature is carried out twice
k signedrun.rs '    let claimed = (at.card)(&card).and_then(|()| worker::claim_plan(at.results, signed.plan_id()));' \
  '    let claimed = (at.card)(&card).and_then(|()| worker::claim_plan(at.results, signed.plan_id()).or(Ok(()))); // knife' \
  each_of_them_is_carried_out_once
# SO9 a card stopped in the queue is not asked about
k signedrun.rs '    let claimed = (at.card)(&card).and_then(|()| worker::claim_plan(at.results, signed.plan_id()));' \
  '    let claimed = (at.card)(&card).or(Ok(())).and_then(|()| worker::claim_plan(at.results, signed.plan_id())); // knife' \
  a_card_stopped_in_the_queue_carries_nothing_out
# SO10 one of these waiting holds every site on the host
k site_operation_dispatch.rs '    let v3 = crate::signedplan::PlanV3::parse(&text).is_some();' \
  '    let v3 = crate::signedplan::PlanV3::parse(&text).is_none(); // knife' \
  they_hold_no_site_and_wait_for_none
# SO11 a key is added with an end already past
k signedplan.rs '    if ends && proof::until_secs(p.get("until")).is_none_or(|u| u <= now) {' \
  '    if ends && proof::until_secs(p.get("until")).is_none() { // knife' \
  what_is_not_a_plan
# SO12 a site's new name keeps a person in, at root
k signedrun.rs '        if row.domain != domain && p.action != signedplan::USER_STOP {' \
  '        if row.domain != domain && !p.action.is_empty() { // knife' \
  the_domain_is_the_sites
# SO13 the same, at the gate
k signedplan.rs '        rows.any(|(_, now)| now == domain || p.action == USER_STOP)' \
  '        rows.any(|(_, now)| now == domain || p.action.is_empty()) // knife' \
  a_new_domain_keeps_nobody_in
# SO14 a line of the plan is not the one that is signed
k signedplan.rs '        let shaped = p.proof_plan(&people).is_some_and(|x| p.is_signed_as(&x));' \
  '        let shaped = p.proof_plan(&people).is_some_and(|x| p.is_signed_as(&x) || proof::signing_payload(&x).is_ok()); // knife' \
  five_people_are_one_plan
# SO15 an owner of some sites does what is for the whole customer
k signedrun.rs '            code: (!signedplan::of_all(self.action())).then(|| self.plan.target.clone()),' \
  '            code: (!signedplan::of_all(self.action()) || true).then(|| self.plan.target.clone()), // knife' \
  which_card_is_asked_about
# SO16 a plan for five is not read to its end
k site_operation_dispatch.rs 'pub(crate) const PLAN_MAX: u64 = 4096;' 'pub(crate) const PLAN_MAX: u64 = 1024; // knife' \
  five_people_are_one_plan
# SO17 a word that is no id keeps a person in
k signedplan.rs '            .to_stop();' '            .clone(); // knife' somebody_is_stopped_by_the_key_alone
# SO18 stopping a person waits for root's file
k signedplan.rs '    matches!(action, REMOVE | USER_STOP | USER_PAUSE | COMPUTER_STOP)' \
  '    matches!(action, REMOVE | USER_PAUSE | COMPUTER_STOP) // knife' only_keeping_out_is_open_without_the_files
# SO19 pausing a person waits for root's file
k signedplan.rs '    matches!(action, REMOVE | USER_STOP | USER_PAUSE | COMPUTER_STOP)' \
  '    matches!(action, REMOVE | USER_STOP | COMPUTER_STOP) // knife' only_keeping_out_is_open_without_the_files
# SO20 a person is let in again without root's file
k signedplan.rs '    matches!(action, REMOVE | USER_STOP | USER_PAUSE | COMPUTER_STOP)' \
  '    matches!(action, REMOVE | USER_STOP | USER_PAUSE | USER_RESUME | COMPUTER_STOP) // knife' only_keeping_out_is_open_without_the_files
# SO21 a person is let in with another kind of key
k signedplan.rs '            let Some(key) = key.ok().filter(|_| kind == PERSON_KEY) else {' \
  '            let Some(key) = key.ok().filter(|_| kind == PERSON_KEY || kind.len() > 11) else { // knife' \
  what_is_not_a_plan
# SO22 another key under a person's signed fingerprint
k signedplan.rs '        let key_is = !matches!(p.action.as_str(), ADD | USER_ADD) || p.key().is_some();' \
  '        let key_is = p.action != ADD || p.key().is_some(); // knife' \
  the_key_is_the_one_its_fingerprint_names
echo "knives-cloud-host-signedops-001c4: 22 bit"
