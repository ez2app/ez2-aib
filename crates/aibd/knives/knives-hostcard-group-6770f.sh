#!/usr/bin/env bash
# aib-knives: os=unix
# H6 甲 (6770f 12-06; PLAN-host-card-by-plan-f163c-1205-r1, ebab8 23:08, fc7f9 22:45): ez2_host_list groups the cards by
# customer, asks each customer's gate once with the owner code not yet expired that expires last, keeps the owner's
# answer off viewer cards, and names each group from the last `plan` answer kept for its customer. Mutants keep names used.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
ks() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail "$3" -- cargo test -p aibd --locked --lib "$3"; }
# HC1 a viewer code may be the actor
ks '        .filter(|r| r.expires_at > now && r.role == "owner")' '        .filter(|r| r.expires_at > now && !r.role.is_empty()) // knife' the_actor_is_an_owner_code_not_yet_expired
# HC2 an expired owner code may be the actor
ks '        .filter(|r| r.expires_at > now && r.role == "owner")' '        .filter(|r| r.expires_at > now.min(0) && r.role == "owner") // knife' the_actor_is_an_owner_code_not_yet_expired
# HC3 the actor is the owner code that expires first
ks '            Some(b) if b.expires_at >= r.expires_at => Some(b),' '            Some(b) if b.expires_at <= r.expires_at => Some(b), // knife' one_customer_is_asked_once_with_the_owner_code_that_expires_last
# HC4 a group lists its codes earliest expiry first
ks '        mine.sort_by_key(|r| std::cmp::Reverse(r.expires_at));' '        mine.sort_by_key(|r| r.expires_at); // knife' one_customer_is_asked_once_with_the_owner_code_that_expires_last
# HC5 a viewer card carries the owner's site_ops answer
ks '            if row.role == "owner" && row.expires_at > now {' '            if row.expires_at > now { // knife' one_customer_is_asked_once_with_the_owner_code_that_expires_last
# HC6 a table that names no plan reads as a plan called none
ks '                Some("none") => json!({"key": row.customer, "name": null, "name_state": "none"}),' '                Some("none!") => json!({"key": row.customer, "name": null, "name_state": "none"}), // knife' the_group_names_the_plan_the_gate_last_answered
# HC7 a plan answer without a name wipes the name kept before
ks '    let Some(n) = name.as_str() else { return };' '    let n = name.as_str().unwrap_or("none"); // knife' the_group_names_the_plan_the_gate_last_answered
