#!/usr/bin/env bash
# aib-knives: os=unix
# HR1–HR13 (c2f0b DESIGN-host-reopen-owner r1; 3e53b PREREAD-host-reopen-owner 11-29): a host seat
# started again from the page (重開 / 換模型 / 清對話) asks the owner, each act with its own ticket
# bound to the seat, the act and every host as it is now; a seat with no mode is refused; a host
# seat takes no permission template, and a lowered dgrs seat waits for the owner's own 重開.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
rp() { python3 -I scripts/knife.py crates/aibd/src/repos.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "repos::tests::$3"; }
rw() { python3 -I scripts/knife.py crates/aibd/src/repos.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test host_seat_reopen_asks "$3"; }
mh() { python3 -I scripts/knife.py crates/aibd/src/managed_host_web.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "managed_host_web::tests::$3"; }
ow() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "owner_ok::tests::$3"; }
pt() { python3 -I scripts/knife.py crates/aibd/src/perm_tpl.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "perm_tpl::tests::$3"; }
pa() { python3 -I scripts/knife.py crates/aibd/src/perm_apply.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "perm_apply::tests::$3"; }
# HR1 a host seat's page restart is the act's, nobody asked
rp '        Some("host") => PageOwner::Host,' \
   '        Some("host") => PageOwner::Free, // knife' \
   a_host_seat_started_again_from_the_page_asks_the_owner
# HR2 a seat with no mode is let through the page gate
rp '    } else if owner == PageOwner::Unknown {' \
   '    } else if owner == PageOwner::Unknown && false {' \
   a_host_seat_started_again_from_the_page_asks_the_owner
# HR3 a host seat is asked with the dgrs restart's ticket (one act's ticket passes for another's)
rw '    let a = if page_owner(meta.mode.as_deref()) == PageOwner::Host {' \
   '    let a = if page_owner(meta.mode.as_deref()) == PageOwner::Host && false {' \
   a_host_seat_started_again_from_the_page_asks_the_owner_each_time
# HR4 a host no longer on the list lets the act go on unasked (the refusal is still made, then
# dropped: taking out its only use made the mutant not compile, a false bite — 90856 17:43)
rw '            Err(code) => return Some(host_rows_refused(code)),' \
   '            Err(code) => { let _ = host_rows_refused(code); return None } // knife: keeps its only use' \
   a_host_seat_started_again_from_the_page_asks_the_owner_each_time
# HR5 a page restart's ticket is the open's
mh '    params["kind"] = json!("reopen_host");' \
   '    params["kind"] = json!("open_host");' \
   a_host_seat_ask_is_bound_to_every_host_and_the_whole_open
# HR6 a page restart's ticket is not bound to the act
mh '    params["act"] = json!(act);' \
   '    params["act"] = json!("restart");' \
   a_host_seat_ask_is_bound_to_every_host_and_the_whole_open
# HR7 the window does not say which seat and which act
ow '                (Some("reopen_host"), Some(act)) => {' \
   '                (Some("reopen_host"), Some(act)) if act.is_empty() => {' \
   the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead
# HR8 a template for a host seat is taken
pt '    BASES.contains(&base) && base != "host"' \
   '    BASES.contains(&base)' \
   what_a_base_cannot_hold_is_named
# HR9 a lowered dgrs seat is restarted by aibd, nobody asked
pa '    crate::repos::page_owner(Some(mode)) != crate::repos::PageOwner::Free' \
   '    crate::repos::page_owner(Some(mode)) == crate::repos::PageOwner::Unknown' \
   an_open_asks_unless_it_is_exactly_the_modes_own
pw() { python3 -I scripts/knife.py crates/aibd/src/perm_apply.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test host_seat_reopen_asks "$3"; }
# HR10 an old host template is applied to a host seat (3e53b PREREAD-next-host-reopen L1)
pw '    if mode == "host" {' \
   '    if mode == "host" && false {' \
   a_host_seat_started_again_from_the_page_asks_the_owner_each_time
# HR11 a lowered dgrs seat is restarted by aibd, nobody asked (the call, not the judgement)
pw '    if waits {' \
   '    if waits && false {' \
   a_host_seat_started_again_from_the_page_asks_the_owner_each_time
# HR12 a lowered dgrs seat keeps running with its old permissions (ebab8 17:09 L3)
pw '    if !waits && st.sessions.in_turn(seat_id) {' \
   '    if waits || st.sessions.in_turn(seat_id) {' \
   a_host_seat_started_again_from_the_page_asks_the_owner_each_time
# HR13 the list stops saying which server a site's container is reached through (fc7f9 11-29;
# 3e53b REVIEW-host-list-via)
mh '        "kind": h.kind, "source": h.source, "via": h.via,' \
   '        "kind": h.kind, "source": h.source, "via": null,' \
   a_site_container_says_its_server_row_not_the_jump_user
echo "knives-host-reopen: 13/13 bite"
