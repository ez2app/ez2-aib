#!/usr/bin/env bash
# aib-knives: os=any
# MS1–MS10 (6770f 11-28, ebab8 21:56 派工 managed_host_add from:"manual" kind=server; DESIGN-host-steps
# r1 B2): a managed server (EU02) is registered by hand, never taken on a host key seen first, an IP
# literal only, reached as a server and never offered for handoff. Each knife breaks one rule and
# turns its test red; nothing connects. Run from the repo root.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
# knife-anchors reads only $1..$9 of a function: one wrapper per file
ms() { python3 -I scripts/knife.py "crates/aibd/src/$1.rs" "$2" "$3" --expect-fail "$1::tests::$4" \
  -- cargo test -p aibd --locked --lib "$1::tests::$4"; }
# MS1 a key sent over the one this machine knew is taken
ms managed_server '        (Some(k), Some(s)) if k != s.trim() => Err("host_key_mismatch"),' '        (Some(k), Some(s)) if k != s.trim() && false => Err("host_key_mismatch"), // knife' the_host_key_is_never_taken_on_first_sight_silently
# MS2 a key never known is said known in the window
ms managed_server '        (None, Some(s)) => Ok((s.trim().to_owned(), false)),' '        (None, Some(s)) => Ok((s.trim().to_owned(), true)), // knife' the_host_key_is_never_taken_on_first_sight_silently
# MS3 a name to resolve later is pinned as the address
ms managed_server '    if r.hostname.parse::<std::net::IpAddr>().is_err() {' '    if r.hostname.parse::<std::net::IpAddr>().is_err() && false { // knife' a_server_is_an_address_a_port_and_a_user_only
# MS4 a revoked host key is taken
ms managed_server '        if l.starts_with("@revoked") {' '        if l.starts_with("@revoked") && false { // knife' the_known_key_is_read_from_ssh_keygen_s_answer
# MS5 a test container is reached as a server (the comparison is not closed)
ms managed_server '        .filter(|r| r.kind == KIND)' '        .filter(|r| !r.kind.is_empty()) // knife' a_manual_server_is_reached_and_never_handed_over
# MS6 the servers are left off the guide's list
ms host_reach '            .map(|h| (h.name.clone(), pin_as(KIND_SERVER, h))),' '            .filter(|_| false).map(|h| (h.name.clone(), pin_as(KIND_SERVER, h))), // knife' a_managed_server_is_on_the_guide_s_list
# MS7 a server's kept answer is pinned as a test machine's
ms host_reach '            .map(|h| (h.name.clone(), pin_as(KIND_SERVER, h))),' '            .map(|h| (h.name.clone(), pin_as(KIND_TEST, h))), // knife' a_managed_server_is_on_the_guide_s_list
# MS8 the window says a key from known_hosts is trusted, not a record an AI can change (3e53b 22:00 1)
ms managed_server '        "key_source": if known { KNOWN_NOTE } else { UNKNOWN_NOTE },' '        "key_source": if known { UNKNOWN_NOTE } else { UNKNOWN_NOTE }, // knife' the_host_key_is_never_taken_on_first_sight_silently
# MS9 the system window's sentence drops what an AI can change (owner_ok)
ms owner_ok '                crate::managed_server::KNOWN_NOTE' '                crate::managed_server::UNKNOWN_NOTE // knife' the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# MS10 a reach line with no from= is shown as if locked to one address (ebab8 / 3e53b 22:05)
ms managed_server '        let locked = l.contains(",from=\"");' '        let locked = !l.is_empty(); // knife' the_host_key_is_never_taken_on_first_sight_silently
