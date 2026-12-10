#!/usr/bin/env bash
# aib-knives: os=any
# SB1–SB48: a seat's right to work on a site, signed once by the owner and held against what is true
# now before every start. Both ways: what lets too much through, and what stops or asks for nothing.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
r() { python3 -I scripts/knife.py crates/aibd/src/site_bind.rs "$2" "$3" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
# SB1 an edited grant is trusted (red on bind_edit_trusted)
r a_grant_edited_after_the_fingerprint_is_not_trusted "if !kept.signed(verify) {" "if false && !kept.signed(verify) {"
# SB2 a grant with no signature is trusted (red on bind_edit_trusted)
r a_grant_edited_after_the_fingerprint_is_not_trusted "            && !self.sig.is_empty()" ""
# SB3 another domain starts unasked (red on bind_change_domain)
r each_change_is_named_with_both_sides "        (\"domain\", &g.domain, domain)," "        (\"domain\", domain, domain),"
# SB4 new tools start unasked (red on bind_change_rights)
r each_change_is_named_with_both_sides "        (\"rights\", &was_rights, &now_rights)," "        (\"rights\", &was_rights, if now_rights.is_empty() { &now_rights } else { &was_rights }),"
# SB5 nothing changed and it asks all the same (red on bind_same_refused)
r nothing_changed_starts_unasked "if changes.is_empty() {" "if false && changes.is_empty() {"
# SB6 an expired card offers a fingerprint (red on bind_blocked)
r no_fingerprint_where_it_would_not_help "if BLOCKED.contains(c) => return Verdict::Blocked(c)" "if BLOCKED.contains(c) => return Verdict::Changed(Vec::new())"
# SB7 a host that cannot be read offers a fingerprint (red on bind_unread)
r no_fingerprint_where_it_would_not_help "Host::No(c) => return Verdict::Unread(c)," "Host::No(_) => return Verdict::Changed(Vec::new()),"
# SB8 a grant taken back works again once its file is put back (red on bind_put_back)
r kept_read_back_and_taken_back "Ok(true) => Err(NOT_BOUND)," "Ok(true) => Ok(kept),"
# SB9 a tool more, the version the same (red on bind_rights_version)
r the_rights_are_the_tools_a_site_seat_gets "        \"mcp__aibd__site_logs\"," ""
s() { python3 -I scripts/knife.py crates/aibd/src/site_seat.rs "$2" "$3" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
# SB10 a tool runs without the right (red on tool_without_right)
s no_site_tool_runs_without_the_right "    (by.may)(&held, ask.need())?;" ""
# SB11 the right taken back while the owner is waited for, and it is sent (red on right_not_read_again)
s no_site_tool_runs_without_the_right "    (by.may)(held, ask.need())?;" ""
# SB12 a grant copied to another seat works there (red on tool_copied_grant)
r a_tool_needs_the_grant_and_the_card "        && g.seat == seat" ""
# SB13 the customer's card has expired and the tools go on (red on tool_after_expiry)
r a_tool_needs_the_grant_and_the_card "    crate::ez2_host::card_of(data, &g.customer, now)?;" "    let _ = now;"
# SB14 a seat's own calls are not given the check (red on right_not_wired)
s no_site_tool_runs_without_the_right "let got = crate::site_bind::may_now(&d2, &s2, &provider, h, need);" "let got: Result<(), &'static str> = { let _ = (&d2, &s2, &provider, h, need); Ok(()) };"
# SB15 a cache flush lives on an older yes of the host (red on need_of_site_cache_flush)
s no_site_tool_runs_without_the_right "Ask::PhpReload { .. } | Ask::CacheFlush { .. } => Need::Act," "Ask::PhpReload { .. } => Need::Act, Ask::CacheFlush { .. } => Need::Read,"
# SB16 the host's yes outlives a sleep (red on yes_slept)
r the_hosts_yes_is_young_or_asked_again "        && wall.checked_sub(said.1).is_some_and(|d| d < FRESH_SECS)" "        && wall >= said.1"
# SB17 the wall clock set back keeps a yes alive (red on yes_wall_set_back)
r the_hosts_yes_is_young_or_asked_again "        .is_some_and(|d| d.as_secs() < FRESH_SECS)" "        .is_some()"
# SB18 the yes is still used after the host's no (red on yes_after_no)
r the_hosts_yes_is_young_or_asked_again "    yes.remove(&g.id);" ""
# SB19 a change asks no host (red on yes_act_on_old_yes)
r the_hosts_yes_is_young_or_asked_again "(need == Need::Read && held)" "held"
# SB20 every read asks the host (red on yes_young_asks)
r the_hosts_yes_is_young_or_asked_again "if need == Need::Card || (need == Need::Read && held) {" "if need == Need::Card || (false && held) {"
# SB21 a call that lived on the earlier yes brings it back after a no (red on yes_came_back)
r an_earlier_yes_does_not_come_back_after_a_no "Some(y) if ok && was != is =>" "Some(y) if ok || was == is =>"
f() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
# SB22 one fingerprint opens a second seat (red on offer_used_twice)
r one_fingerprint_opens_one_seat "        all.remove(i)" "        let x = &mut all[i]; Offer { ticket: x.ticket.clone(), grant: x.grant.clone(), resource: x.resource.clone(), by: x.by.clone(), again: x.again.clone() }"
# SB23 a yes for one site opens another (red on offer_other_site)
r one_fingerprint_opens_one_seat "    let same = o.by == by" "    let same = true || o.by == by"
# SB24 a yes without a signature is kept (red on offer_unsigned)
r one_fingerprint_opens_one_seat "o.by.clone())).filter(|s| !s.is_empty())?;" "o.by.clone()))?;"
# SB25 a site seat asks for the fingerprint at every start (red on site_seat_asked_again)
f a_site_seat_starts_again_unasked_and_checked crates/aibd/src/repos.rs "} else if owner == PageOwner::Site {" "} else if false {"
# SB26 a start is not checked (red on site_seat_started_unchecked)
f a_site_seat_starts_again_unasked_and_checked crates/aibd/src/seats.rs "move || crate::site_bind::start(&data, &id, &provider)" "move || { let _ = (&data, &id, &provider); Ok::<_, &'static str>(crate::site_bind::Verdict::Same) }"
# SB27 any file the list names is told to the AI (red on site_role_unchecked)
f a_site_seat_starts_again_unasked_and_checked crates/aibd/src/seats.rs "crate::persona_write::role_is_its_card(&text, &path, &uid, &sha)" "{ let _ = (&text, &path, &uid, &sha); Ok::<(), &'static str>(()) }"
# SB28 the card's file is not read by its rules (red on role_of_another)
f a_site_seat_is_told_only_its_personas_own_card crates/aibd/src/persona_write.rs "        .and_then(|real| read_checked(&real, uid, sha))" "        .map(|_| { let _ = (uid, sha); })"
# SB29 a yes to a new seat does for one that is there (red on offer_new_as_again)
r one_fingerprint_opens_one_seat "        && o.again.as_deref() == again" "        && (o.again.as_deref() == again || !o.ticket.is_empty())"
# SB30 a new grant leaves the old one good (red on old_grant_back)
r a_new_grant_ends_the_old_one "    std::fs::write(off_file(data, &old.grant.id)?, b\"\").map_err(|_| \"store\")?;" "    let _ = old;"
# SB31 a grant that cannot be read cannot be taken back
r a_grant_that_cannot_be_read_can_be_taken_back "        Err(UNREAD) => false," ""
# SB32 the page is told the tools the wrong way round (red on diff_wrong)
r what_was_added_and_what_went "    Some((not_in(now, was), not_in(was, now)))" "    Some((not_in(was, now), not_in(now, was)))"
# SB33 a fingerprint is asked for though nothing changed (red on renew_same)
r a_new_fingerprint_only_where_it_helps "        (Verdict::Same, _) => Err(crate::site_bind_page::SAME)," "        (Verdict::Same, _) => Ok(old.grant.held()),"
# SB34 a grant that cannot be read is shown as none (red on unread_shown_as_none)
f the_page_is_told_what_a_fingerprint_can_mend crates/aibd/src/site_bind_page.rs "        Err(c) => (\"unread\", Some(*c), &[])," "        Err(c) => (\"none\", Some(*c), &[]),"
# SB35 a field nobody reads is taken (red on field_taken)
f a_body_names_one_seat_and_nothing_unknown crates/aibd/src/site_bind_page.rs "        .all(|k| k == \"type\" || k == \"seat\" || more.contains(&k.as_str()))" "        .all(|k| k == \"type\" || k == \"seat\" || more.contains(&k.as_str()) || k == \"ticket\")"
# SB36 the cards of a seat with no right stay open (red on end_step_missing)
f the_end_takes_the_right_first crates/aibd/src/site_bind_watch.rs "    crate::site_seat::seat_ended(seat);" ""
# SB37 an ended seat keeps its windows (red on ended_window)
f an_ended_seat_has_no_window_and_no_card crates/aibd/src/site_seat.rs "        self.open.retain(|w| w.0 != seat);" "        let _ = &self.open;"
# SB38 a card of an ended seat can still be let go on (red on ended_card)
f an_ended_seat_has_no_window_and_no_card crates/aibd/src/site_seat.rs "self.waiting.iter_mut().filter(|c| c.seat == seat)" "self.waiting.iter_mut().filter(|c| c.seat != c.seat)"
# SB39 a seat goes on after the host's no (red on no_goes_on)
f only_a_known_end_of_the_right_stops_a_seat crates/aibd/src/site_bind_watch.rs "        Ok(Verdict::Blocked(c)) => Some(*c)," "        Ok(Verdict::Blocked(_)) => None,"
# SB40 a seat is stopped because the host was not reached (red on not_known_stopped)
f only_a_known_end_of_the_right_stops_a_seat crates/aibd/src/site_bind_watch.rs "        Ok(Verdict::Same | Verdict::Unread(_)) | Err(_) => None," "        Ok(Verdict::Unread(c)) => Some(*c), Ok(Verdict::Same) | Err(_) => None,"
# SB41 the look comes too seldom (red on watch_too_slow)
f a_right_that_ended_is_seen_within_five_minutes crates/aibd/src/timers.rs "    secs(100)," "    secs(300),"
# SB42 a start is not watched (red on start_not_watched)
f the_watch_is_wired crates/aibd/src/seats.rs "                crate::site_bind_watch::started(st, seat_id);" ""
# SB43 the host's no at a tool leaves the seat running (red on no_at_a_tool_goes_on)
f the_watch_is_wired crates/aibd/src/site_seat.rs "crate::site_bind_watch::stop(&st2, &sid2, code)" "{ let _ = (&st2, &sid2, code); }"
# SB44 a tool told no does not end the seat (red on no_not_an_end)
r a_tool_told_no_ends_the_seat_and_not_known_does_not "    [NOT_BOUND, CHANGED]" "    [NOT_BOUND, UNREAD]"
# SB45 a site seat gets one more built-in tool and no new version (red on bind_sandbox_version)
f the_sandbox_is_the_one_of_the_rights_version crates/aib-seatopen/src/lib.rs "pub const SITE_BUILTINS: &str = \"Read,Glob,Grep,Edit,Write\";" "pub const SITE_BUILTINS: &str = \"Read,Glob,Grep,Edit,Write,Bash\";"
t() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --test site_bind_page "$1"; }
# SB46 a seat that manages no site is taken (red on safe_seat_taken)
t the_page_manages_a_bound_ai crates/aibd/src/site_bind_page.rs "        .filter(|m| m.mode.as_deref() == Some(MODE))" "        .filter(|m| m.mode.as_deref() != Some(\"\"))"
# SB47 a persona that is not there is given (red on unknown_persona_given)
t the_page_manages_a_bound_ai crates/aibd/src/site_bind_page.rs "        if !cards.iter().any(|c| c.uid == uid) {" "        if cards.iter().any(|c| c.uid == uid && c.uid.is_empty()) {"
# SB48 the end says done and the right stays (red on still_bound)
t the_page_manages_a_bound_ai crates/aibd/src/site_bind_page.rs "        let off = match site_bind::unbind(&crate::registry::data_of(&s), &seat) {" "        let off = match site_bind::of_seat(&crate::registry::data_of(&s), &seat).map(|_| ()) {"
