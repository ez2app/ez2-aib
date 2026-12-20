#!/usr/bin/env bash
# aib-knives: os=unix
# r43 (Andy 12-17 「照建議」; afb95 q_33282abd): a key account's budget made looser needs the
# owner's fingerprint; tighter does not; aibd judges it; before and after whole or refused.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kc() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "account_relay::tests::$3"; }
# KC1 a cap removed (null) needs no fingerprint
kc '        (Some(None), _) => true,' '        (Some(None), _) => before.is_none() && false,' \
   a_key_budget_made_looser_needs_the_owner_and_a_tighter_one_does_not
# KC2 a cap raised needs no fingerprint
kc '        (Some(Some(a)), Some(b)) => a > b,' '        (Some(Some(a)), Some(b)) => a > b && false,' \
   a_key_budget_made_looser_needs_the_owner_and_a_tighter_one_does_not
# KC3 the month's count set back needs no fingerprint
kc '    cap_looser || (reset && spent > 0.0)' '    cap_looser || (reset && spent > 0.0 && false)' \
   a_key_budget_made_looser_needs_the_owner_and_a_tighter_one_does_not
# KC4 a tighter change is asked a fingerprint too
kc '    cap_looser || (reset && spent > 0.0)' '    cap_looser || (reset && spent > 0.0) || cap.is_some()' \
   a_key_budget_made_looser_needs_the_owner_and_a_tighter_one_does_not
# KC5 another field (a period, a currency) is let by
kc '        .is_some_and(|o| o.keys().all(|k| KEY_CAP_FIELDS.contains(&k.as_str())))' \
   '        .is_some_and(|o| o.keys().all(|k| KEY_CAP_FIELDS.contains(&k.as_str()) || true))' \
   a_key_budget_made_looser_needs_the_owner_and_a_tighter_one_does_not
# KC6 a window too long is shown instead of refused (object_shown cuts past RESOURCE_MAX with …, so
# the length bound alone is no mutation: KSEQ 6 MISSES in 18992-r43cap-ecdfac6ae; both checks let go)
kc '    (s.chars().count() <= crate::owner_ok::RESOURCE_MAX && crate::owner_ok::object_shown(&s) == s)' \
   '    (s.chars().count() <= crate::owner_ok::RESOURCE_MAX * 2 || crate::owner_ok::object_shown(&s) == s)' \
   a_key_budget_window_says_before_and_after_whole_or_not_at_all
# KC7 the book is written without the fingerprint's ticket checked
kc '        if !crate::owner_ok::approved_for(&ticket, &ask) {' \
   '        if !crate::owner_ok::approved_for(&ticket, &ask) && ticket.is_empty() {' \
   a_looser_key_budget_is_written_only_after_its_fingerprint
# KC8–KC15 (NOTE-key-cap-vendor-18992-1219 r2; afb95 Appendix 1; aeb5c r2 L1 / L2): the window and
# the page name the vendor; a reset is said for what was asked; the count is on the page only;
# the cap before and after and the reset are what is signed.
# KC8 the window does not say the vendor (reason: vendors_look_alike)
kc '    let words = key_cap_words(&a.family, label, before, after, reset)?;' \
   '    let words = key_cap_words(label, label, before, after, reset)?;' \
   a_key_budget_is_asked_by_vendor_and_bound_to_the_cap_and_the_reset
# KC9 the page does not say the vendor (reason: vendor_not_on_page)
kc '        {"k": "家", "v": a.family},' '        {"k": "帳號", "v": a.family},' \
   a_key_budget_is_asked_by_vendor_and_bound_to_the_cap_and_the_reset
# KC10 every key is said to be claude's (reason: vendors_look_alike)
kc '    let words = key_cap_words(&a.family, label, before, after, reset)?;' \
   '    let words = key_cap_words("claude", label, before, after, reset)?;' \
   a_key_budget_is_asked_by_vendor_and_bound_to_the_cap_and_the_reset
# KC11 the count set back is not said (reason: reset_not_said)
kc '        if reset { ";本月累計歸零" } else { "" }' \
   '        if reset && label.is_empty() { ";本月累計歸零" } else { "" }' \
   a_key_budget_window_says_before_and_after_whole_or_not_at_all
# KC12 the count is in the line that is signed (reason: count_in_the_approval)
kc '        resource: words,' '        resource: format!("{words};累計 ${spent:.2}"),' \
   a_key_budget_is_asked_by_vendor_and_bound_to_the_cap_and_the_reset
# KC13 the reset is not bound (reason: params_not_bound)
kc '            "cap_after": after, "reset_spent": reset}))' '            "cap_after": after}))' \
   a_key_budget_is_asked_by_vendor_and_bound_to_the_cap_and_the_reset
# KC14 the cap before is not bound (reason: params_not_bound)
kc '        params: serde_json::to_vec(&json!({"id": a.id, "cap_before": before,' \
   '        params: serde_json::to_vec(&json!({"id": a.id,' \
   a_key_budget_is_asked_by_vendor_and_bound_to_the_cap_and_the_reset
# KC15 a reset asked at a count of 0 is not said (reason: count_in_the_approval)
kc '    let words = key_cap_words(&a.family, label, before, after, reset)?;' \
   '    let words = key_cap_words(&a.family, label, before, after, reset && spent > 0.0)?;' \
   a_key_budget_is_asked_by_vendor_and_bound_to_the_cap_and_the_reset
