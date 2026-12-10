#!/usr/bin/env bash
# aib-knives: os=unix
# SA1–SA36: a site seat starts with the very words its right is for, in its own folder; a new
# fingerprint never takes a chat to another customer; an end is an end.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
f() { python3 -I scripts/knife.py "crates/aibd/src/$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
a() { f "$1" site_bind_args.rs "$2" "$3"; }
b() { f "$1" site_bind.rs "$2" "$3"; }
# SA1 the start is not looked at (red on start_not_looked_at)
f the_look_is_the_last_step_before_the_start seats.rs "            crate::site_bind_args::start_refusal(&sessions, &id, &words)" "            { let _ = (&sessions, &id, &words); None::<String> }"
# SA2 a word nobody listed goes in (red on word_joined: a listed word with its value joined to it is none of the list)
a a_word_more_less_or_twice_is_refused "            return Some(format!(\"unknown:{}\", name(w)));" "            let _ = name(w); continue;"
# SA3 a word given twice (red on word_twice)
a a_word_more_less_or_twice_is_refused "        if seen.iter().any(|s| s.0 == *flag) {" "        if seen.iter().any(|s| s.0 == *flag && s.0.is_empty()) {"
# SA4 a word left out (red on word_less)
a a_word_more_less_or_twice_is_refused "!optional(t) && missing(f))" "!optional(t) && missing(f) && f.is_empty())"
# SA5 another value (red on word_other_value)
a a_word_more_less_or_twice_is_refused "                Takes::Exactly(x) => v == x," "                Takes::Exactly(x) => v.len() >= x.len().min(0),"
# SA6 aibd's own file swapped for another (red on word_other_value)
a a_word_more_less_or_twice_is_refused "                Takes::PromptFile => prompt_ok(Path::new(v), own.private)," "                Takes::PromptFile => prompt_ok(Path::new(v), own.private) || !v.is_empty(),"
# SA7 a tool outside the version (red on tool_more)
a a_tool_outside_the_version_is_refused "        .all(|(i, t)| row.contains(t) && !all[..i].contains(t))" "        .all(|(i, t)| row.contains(t) || !all[..i].contains(t))"
# SA8 the sandbox switched off on the way (red on settings_changed)
a the_settings_hold_the_sandbox_and_only_aibds_own_beside_it "denied.contains(d)) && now == base" "denied.contains(d)) && now.is_object() == base.is_object()"
# SA9 a folder it may not read is taken off the list (red on settings_changed)
a the_settings_hold_the_sandbox_and_only_aibds_own_beside_it "    must.iter().chain(&own.deny).all(|d| denied.contains(d))" "    must.iter().chain(&own.deny).all(|d| denied.contains(d) || !d.is_empty())"
# SA10 a hook that is not aibd's (red on settings_changed)
a the_settings_hold_the_sandbox_and_only_aibds_own_beside_it "    if hooks.is_some_and(|h| h != own.hooks) {" "    if hooks.is_some_and(|h| h != own.hooks && h.is_null()) {"
# SA11 another account's key helper (red on settings_changed)
a the_settings_hold_the_sandbox_and_only_aibds_own_beside_it "    if helper != own.key_helper.clone().map(Value::from) {" "    if helper.is_none() && own.key_helper.is_some() {"
# SA12 a seat on another account does not start (red on start_refused)
a every_way_a_site_seat_starts_is_let_through "o.remove(\"apiKeyHelper\")" "o.remove(\"apiKeyHelper\").filter(|_| false)"
# SA13 a reopen does not start (red on start_refused)
b every_way_a_site_seat_starts_is_let_through "        (\"--resume\", Takes::Id)," ""
# SA14 a model chosen does not start (red on start_refused)
b every_way_a_site_seat_starts_is_let_through "        (\"--model\", Takes::Model)," ""
# SA15 the start's folder is not looked at (red on start_in_any_folder)
f the_seats_folder_is_looked_at_at_the_start_and_at_every_tool seats.rs "crate::site_seat::own_folder(&sessions, &id, &dir)" "{ let _ = (&sessions, &id, &dir); Ok::<(), &'static str>(()) }"
# SA16 a tool's folder is not looked at (red on tool_in_any_folder)
f the_seats_folder_is_looked_at_at_the_start_and_at_every_tool site_seat.rs "move || own_folder(&sessions, &own, &meta.cwd)).await" "move || { let _ = (&sessions, &own); Ok::<_, &'static str>(std::path::PathBuf::from(&meta.cwd)) }).await"
# SA17 any folder will do (red on other_folder)
f a_site_seat_works_in_its_own_folder_only site_seat.rs "        (Some(a), Some(b)) if a == b => Ok(own)," "        (Some(_), Some(_)) => Ok(own),"
# SA18 a link in its place is followed (red on folder_is_a_link)
f a_site_seat_works_in_its_own_folder_only site_seat.rs "        let m = std::fs::symlink_metadata(p).ok()?;" "        let m = std::fs::metadata(p).ok()?;"
# SA19 a link higher up is refused (red on link_above_refused)
f a_site_seat_works_in_its_own_folder_only site_seat.rs "        (Some(a), Some(b)) if a == b => Ok(own)," "        (Some(a), Some(b)) if a == b && own == Path::new(cwd) => Ok(own),"
# SA20 a fingerprint is offered on a grant nobody signed (red on renew_unsigned)
b a_new_fingerprint_only_where_it_helps "    !changes.is_empty()" "    changes.len() < 99"
# SA21 a fingerprint takes the chat to another customer (red on renew_other_customer)
b a_new_fingerprint_only_where_it_helps "[\"domain\", \"provider\", \"rights\"].contains(&c.what)" "[\"customer\", \"domain\", \"provider\", \"rights\"].contains(&c.what)"
# SA22 another domain cannot be confirmed (the test's own words: renew_refused)
b a_new_fingerprint_only_where_it_helps "[\"domain\", \"provider\", \"rights\"].contains(&c.what)" "[\"provider\", \"rights\"].contains(&c.what)"
# SA23 the page is told to offer it all the same (red on mend_offered_for_nothing)
f the_page_is_told_what_a_fingerprint_can_mend site_bind_page.rs "        \"renew\": site_bind::mended(changes)," "        \"renew\": site_bind::mended(changes) || changes.is_empty(),"
# SA24 a grant taken back meanwhile comes back (red on replaced_after_the_end)
b a_grant_taken_back_meanwhile_is_not_replaced "    if of_seat(data, &old.grant.seat)? != *old {" "    if of_seat(data, &old.grant.seat).is_ok_and(|k| k != *old) {"
# SA25 the grant stays when its mark cannot be written (red on grant_left_without_a_mark)
b the_grant_goes_also_when_its_mark_cannot_be_written "    let gone = std::fs::remove_file(file(data, seat)?).is_ok();" "    let gone = !marked || std::fs::remove_file(file(data, seat)?).is_ok();"
# SA26 an end that cannot be written leaves the program running (red on end_not_written_goes_on)
f the_end_takes_the_right_first site_bind_page.rs "            Err(_) => Err(site_bind::NOT_OFF)," "            Err(_) => return Err(site_bind::NOT_OFF),"
# SA27 a removed card leaves its AIs running (red on card_gone_goes_on)
f the_watch_is_wired ez2_host.rs "crate::site_bind_watch::card_gone(&s2, &customer)" "{ let _ = (&s2, &customer); }"
# SA28 one customer after the other (red on asked_in_turn)
f one_customers_silence_holds_up_no_other site_bind_watch.rs "                Some((c, t.spawn_scoped(s, move || ask(c)).ok()?))" "                let x = t.spawn_scoped(s, move || ask(c)).ok()?; while !x.is_finished() { std::thread::yield_now(); } Some((c, x))"
# SA29 a watch that fell over is never begun again (red on watch_stays_gone)
f a_watch_that_fell_over_is_begun_again site_bind_watch.rs "        if std::thread::panicking() {" "        if !std::thread::panicking() {"
# SA30 a persona's allowed address opens for a site seat (red on site_seat_allowed_by_persona)
f valid_signed_row_holds_and_forged_or_tampered_row_is_refused net_allow.rs "    if mode == crate::site_seat::MODE {" "    if mode.is_empty() {"
# SA31 the file in the way is not named (red on file_not_named)
f the_file_in_the_way_is_named site_bind_page.rs "    let here = found.parent()? == dir.canonicalize().ok()?;" "    let here = found.parent()? == dir.join(\"x\");"
# SA32 aibd's other folders need not be named (red on rest_not_named)
a the_settings_hold_the_sandbox_and_only_aibds_own_beside_it "crate::seats::WORK_DENY_NAMES.iter().map(|n| real.join(n))" "crate::seats::WORK_DENY_NAMES.iter().take(0).map(|n| real.join(n))"
# SA33 another grant does for the one that was checked (red on still_by_another)
b a_right_that_ended_on_the_way_starts_nothing "    if of_seat(data, &was.grant.seat)? == *was {" "    if of_seat(data, &was.grant.seat)?.grant.seat == was.grant.seat {"
# SA34 the right is not looked at again at the last step (red on end_on_the_way_not_seen)
f the_watch_is_wired seats.rs "crate::site_bind::still(&data, was.as_ref())" "{ let _ = (&data, &was); Ok::<(), &'static str>(()) }"
# SA35 nor right after the start (red on end_on_the_way_not_seen)
f the_watch_is_wired seats.rs "crate::site_bind_watch::ended_meanwhile(&st2, &id, right.as_ref())" "{ let _ = (&st2, &id, &right); None::<&'static str> }"
# SA36 a program that goes on is called stopped (red on still_runs_not_told)
f a_program_that_could_not_be_stopped_is_not_called_stopped site_bind_watch.rs "    if stopped {" "    if stopped || !code.is_empty() {"
