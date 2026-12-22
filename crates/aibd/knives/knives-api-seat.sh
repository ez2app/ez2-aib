#!/usr/bin/env bash
# aib-knives: os=unix
# 金鑰櫃 and API 金鑰開席, the first part (crates/aibd/src/vault, crates/aibd/src/api_seat): a key with no cap
# is not used, the money is held and on disk before anything can be sent and never passes the cap, a cost
# that is not known counts whole, a price that is not understood is not used, and what may have been paid
# for is not sent again. Each rule broken turns its test red. From the repo root.
set -euo pipefail
umask 022  # self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
v() { python3 -I scripts/knife.py crates/aibd/src/vault/mod.rs "$1" "$2" --expect-fail "vault::tests::$3" \
        -- cargo test -p aibd --locked --lib "vault::tests::$3"; }
m() { python3 -I scripts/knife.py crates/aibd/src/vault/money.rs "$1" "$2" --expect-fail "vault::money::tests::$3" \
        -- cargo test -p aibd --locked --lib "vault::money::tests::$3"; }
l() { python3 -I scripts/knife.py crates/aibd/src/vault/limit.rs "$1" "$2" --expect-fail "vault::limit::tests::$3" \
        -- cargo test -p aibd --locked --lib "vault::limit::tests::$3"; }
p() { python3 -I scripts/knife.py crates/aibd/src/api_seat/price.rs "$1" "$2" --expect-fail "api_seat::price::tests::$3" \
        -- cargo test -p aibd --locked --lib "api_seat::price::tests::$3"; }
c() { python3 -I scripts/knife.py crates/aibd/src/api_seat/chat.rs "$1" "$2" --expect-fail "api_seat::chat::tests::$3" \
        -- cargo test -p aibd --locked --lib "api_seat::chat::tests::$3"; }
CAP=the_cap_is_reached_exactly_and_never_passed
KNOWN=a_cost_that_is_not_known_is_the_whole_hold
BOOK=a_book_that_is_not_whole_or_is_gone_sends_nothing
MONTH=a_month_starts_on_its_first_day_in_utc_and_never_goes_back
HELD=a_key_the_provider_does_not_hold_is_not
FREE=what_surely_never_got_there_is_free_and_nothing_else_is
ODD=a_model_whose_cost_is_not_understood_cannot_be_picked
# AK1 a key used without asking needs no cap
v '(Class::Auto, None | Some(0)) => Err' '(Class::Auto, Some(0)) => Err' a_key_with_no_cap_is_neither_kept_nor_read
# AK2 the rules are not looked at when the index is read
v '        i.check().map_err(|_| VaultError::IndexUnread)?;' '' a_key_with_no_cap_is_neither_kept_nor_read
# AK3 two keys of one id
v 'if !seen.insert(&k.id) {' 'if !seen.insert(&k.id) && k.label.is_empty() {' an_index_that_is_not_whole_gives_nothing_and_is_left_as_it_is
# AK4 an index others may read is used
v 'if !crate::sealed_key::opened_private(&m, p) {' 'if !m.is_file() {' an_index_others_can_read_or_a_link_is_refused
# AK5 an index that cannot be read is written over
v '        Index::read(p)?;' '' an_index_that_is_not_whole_gives_nothing_and_is_left_as_it_is
# AK6 an index of any size is read
v 'if b.len() as u64 > max {' 'if b.len() as u64 > max && b.is_empty() {' an_index_that_is_not_whole_gives_nothing_and_is_left_as_it_is
# AK7 a message goes out with no cap
m 'cap.filter(|c| *c > 0)' 'cap.or(Some(9))' no_cap_sends_nothing
# AK8 what is still out is not counted
m '.fold(self.settled_micro, |a, h| a.saturating_add(h.hold_micro))' '.fold(self.settled_micro, |a, _| a)' $CAP
# AK9 the last millionth of the cap cannot be used
m 'if hold_micro > left {' 'if hold_micro >= left {' $CAP
# AK10 past the cap
m 'if hold_micro > left {' 'if hold_micro > cap {' $CAP
# AK11 read outside the lock: two get the last of it
m '        let out = f(&mut b)?;' '        drop(_one); std::thread::sleep(std::time::Duration::from_millis(50)); let out = f(&mut b)?;' two_at_once_do_not_both_get_the_last_of_it
# AK12 a cost that is not known is nothing
m 'End::Unknown => (h.hold_micro, How::Estimated, None),' 'End::Unknown => (0, How::Estimated, None),' $KNOWN
# AK13 nothing for a model that costs is believed
m 'Some(0) if paid && !idle => End::Unknown,' 'Some(0) if paid && idle => End::Unknown,' $KNOWN
# AK14 work not told is taken as none
m '== Some(0);' '.unwrap_or(0) == 0;' $KNOWN
# AK15 another company's key is not seen
m 'Value::Bool(false))' 'Value::Bool(_))' $KNOWN
# AK16 a cost above the hold is cut to it
m '=> (c, How::Reported, Some(Pause::OverHold)),' '=> (h.hold_micro, How::Reported, Some(Pause::OverHold)),' a_cost_above_the_hold_is_counted_as_it_is_and_stops_the_key
# AK17 and the key goes on
m '=> (c, How::Reported, Some(Pause::OverHold)),' '=> (c, How::Reported, None),' a_cost_above_the_hold_is_counted_as_it_is_and_stops_the_key
# AK18 one that ends well starts the key again
m 'a.paused = a.paused.or(paused);' 'a.paused = paused;' a_cost_above_the_hold_is_counted_as_it_is_and_stops_the_key
# AK19 a part of a millionth is dropped
m 'Some(n.saturating_add(u64::from(more)))' 'Some(n.saturating_add(u64::from(more && n > 1)))' dollars_are_rounded_up_to_a_millionth
# AK20 what was out when aibd stopped is given back
m 'let whole = h.hold_micro;' 'let whole = h.hold_micro.min(0);' what_was_out_when_aibd_stopped_is_counted_whole
# AK21 a clock set back starts the month again
m 'if month > self.month.as_str() {' 'if month != self.month.as_str() {' $MONTH
# AK22 last month's message is counted in this one
m 'if h.month == self.month {' 'if !h.month.is_empty() {' $MONTH
# AK23 a message sent with the clock set back is not counted
m 'month: a.month.clone(),' 'month: month_of(now),' $MONTH
# AK24 a month a wrong clock put ahead stays
m 'a.month = month_of(now).min(std::mem::take(&mut a.month));' 'a.month = month_of(now).max(std::mem::take(&mut a.month));' a_month_a_wrong_clock_put_ahead_is_put_right_by_the_person
# AK25 a book taken away is a new one
m 'return if used {' 'return if used && self.path.exists() {' $BOOK
# AK26 a book of another version is read
m 'self.v == BOOK_V' 'self.v >= BOOK_V' $BOOK
# AK27 it goes out though the hold could not be written
m 'crate::platform::write_private_file(&self.path, &bytes).map_err(|_| SpendNo::BookUnread)' 'let _ = crate::platform::write_private_file(&self.path, &bytes); Ok(())' $BOOK
# AK28 a used key with no row in the book is a new one
m 'if used && !self.keys.contains_key(key) {' 'if used && self.keys.is_empty() {' $BOOK
# AK29 of two rows of a key the last is taken
m 'if out.insert(k, v).is_some() {' 'if out.insert(k, v).is_some() && out.is_empty() {' $BOOK
# AK30 a month that is none is read
m '                is_month(&a.month)' '                !a.month.contains("/")' $BOOK
# AK31 a hold of a month to come is read
m '&& h.month <= a.month' '' $BOOK
# AK32 a cost that could not be written is lost
m 'self.owed().push((p, end, now));' 'let _ = (p, end, now);' a_cost_that_could_not_be_written_is_written_before_the_next_hold
# AK33 near the cap is told every time
m 'a.warned |= near;' 'a.warned |= near && cap == 0;' near_the_cap_is_told_once_a_month
# AK34 a key that can change other keys
l 'Some(true) => return Err(NotAuto::Management),' 'Some(true) => {}' $HELD
# AK35 no limit at the provider is taken as one
l 'Value::Null => return Err(NotAuto::NoLimit),' 'Value::Null => cap,' $HELD
# AK36 a limit above the cap
l 'if limit > cap {' 'if limit > cap.saturating_add(1) {' $HELD
# AK37 one that starts again each day
l 'if s == "monthly" => {}' 'if s != "weekly" => {}' $HELD
# AK38 what it costs at other companies is not looked at
l '> 0 {' '> cap {' $HELD
# AK39 too little left there
l '|| money(left)? < need {' '|| money(left)? < need.min(1) {' $HELD
# AK40 a price that is not told is read as one
p '    if !digits(whole) ||' '    let whole = whole.trim_start_matches("-"); if !digits(whole) ||' a_price_is_read_exactly_or_not_at_all
# AK41 a fee that is not known is passed over
p '&& fee != Some(0) {' '&& fee.is_none() {' $ODD
# AK42 the price for longer messages is passed over
p 'dearest(o.as_object()?, m)?;' 'o.as_object()?;' the_dearest_of_each_fee_is_what_counts
# AK43 a model that makes pictures
p 'if out.len() != 1 ||' 'if out.is_empty() ||' $ODD
# AK44 the most is rounded down
p 'pico.div_ceil(1_000_000)' 'pico.checked_div(1_000_000).unwrap_or(0)' the_most_a_message_can_cost_is_rounded_up
# AK45 a search is not held for
p 'u128::from(self.search_pico)' 'u128::from(self.search_pico.min(1))' the_most_a_message_can_cost_is_rounded_up
# AK46 a company may ask any fee for a request
p 'dollars(self.request_pico, 1_000_000_000_000, 12)' 'dollars(self.request_pico, 1, 1)' the_price_sent_is_the_price_held
# AK47 any price will do
c '            "max_price": model.max_price(),' '' a_request_states_its_price_and_holds_for_its_own_bytes
# AK48 held for less than is sent
c 'most_micro(bytes.len(),' 'most_micro(bytes.len() / 2,' a_request_states_its_price_and_holds_for_its_own_bytes
# AK49 a time-out is free, and is sent again
c 'Some(6 | 7 | 35 | 60)' 'Some(6 | 7 | 28 | 35 | 60)' $FREE
# AK50 no connection is charged
c 'Some(6 | 7 | 35 | 60)' 'Some(6 | 35 | 60)' $FREE
# AK51 an answer that cannot be read is free
c '        return no(Why::Unknown, End::Unknown);' '        return no(Why::Unknown, End::NotSent);' $FREE
# AK52 a cost told with a refusal is not counted
c 'usage.map_or(End::NotSent, |u| end_of(Some(u), paid))' 'usage.map_or(End::NotSent, |_| End::NotSent)' one_turned_away_is_free_unless_it_says_otherwise
# AK53 an error inside a good answer is taken as said
c '|| there("/choices/0/error") ||' '||' an_error_inside_a_good_answer_is_an_error
# AK54 what was paid for is sent again
c 'self.end == End::NotSent && matches!' 'self.end != End::Unknown && matches!' one_turned_away_is_free_unless_it_says_otherwise
# AK55 an answer that was cut does not say so
c '|| text.len() < all.len(),' ',' an_answer_is_its_text_and_says_when_it_was_cut
# AK56 an answer that broke off is taken as whole
c '|| ended == Some("error")' '' an_error_inside_a_good_answer_is_an_error
# AK57 one call that is too long loses the answer
c '.unwrap_or_else(|| json!({"too_long": true}).to_string()),' '?,' tools_asked_for_and_what_they_gave_go_back_as_they_came
# AK58 the last request may ask for tools
c 'json!(if last { "none" }' 'json!(if last && lines.is_empty() { "none" }' a_request_states_its_price_and_holds_for_its_own_bytes
# The seat's own files (crates/aibd/src/api_seat/files.rs).
f() { python3 -I scripts/knife.py crates/aibd/src/api_seat/files.rs "$1" "$2" --expect-fail "api_seat::files::tests::$3" \
        -- cargo test -p aibd --locked --lib "api_seat::files::tests::$3"; }
# AK59 a name that means another file on Windows is taken
f 'if !aib_sys::winhold::name_ok(name) {' 'if name.is_empty() {' a_way_out_of_the_folder_is_refused
# AK60 a name that begins with a dot is read
f 'low.starts_with('"'"'.'"'"')' 'low.starts_with('"'"'/'"'"')' names_that_are_not_shown_are_not_read
# AK61 a dot after a character no one sees is read
f 'if name.chars().any(odd)' 'if name.chars().any(odd) && low.is_empty()' names_that_are_not_shown_are_not_read
# AK62 a key's file is read
f '|| keys.iter().any(|k| low.ends_with(k))' '|| keys.is_empty()' names_that_are_not_shown_are_not_read
# AK63 another spelling of a letter hides the name
f 'name.to_lowercase()' 'name.to_ascii_lowercase()' names_that_are_not_shown_are_not_read
# AK64 a character some disks pass over hides the dot
f '|| ('"'"'\u{206A}'"'"'..='"'"'\u{206F}'"'"').contains(&c)' '' names_that_are_not_shown_are_not_read
# AK65 a folder of long names is given without an end
f 'long <= GIVE_MAX' 'long > 0' a_folder_is_listed_without_what_is_not_shown
# AK66 what is not shown is listed
f 'rows.retain(|r| shown(&r.name).is_ok());' '' a_folder_is_listed_without_what_is_not_shown
# AK67 a folder's link is followed
f '        .union(OFlag::O_NOFOLLOW)' '' nothing_is_read_through_a_link_or_a_second_name
# AK68 a file's link is followed
f 'let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW |' 'let flags = OFlag::O_RDONLY |' nothing_is_read_through_a_link_or_a_second_name
# AK69 a file with a second name is read
f 'if !m.is_file() || m.nlink() != 1 {' 'if !m.is_file() || m.nlink() == 0 {' nothing_is_read_through_a_link_or_a_second_name
# AK70 a pipe is waited for
f ' | OFlag::O_NONBLOCK;' ';' a_pipe_does_not_hold_it_up
# AK71 a file that is too large is given
f 'if bytes.len() as u64 > FILE_MAX {' 'if bytes.len() as u64 > FILE_MAX + 1 {' only_a_small_text_file_is_given
# AK72 what is not text is given
f 'filter(|t| !t.contains('"'"'\0'"'"'))' 'filter(|t| !t.is_empty())' only_a_small_text_file_is_given
# AK73 a field it does not have is passed over
f 'let a: ReadArgs = serde_json::from_str(args)' 'let mut v: Value = serde_json::from_str(args).unwrap_or_default(); if let Some(o) = v.as_object_mut() { o.remove("write"); } let a: ReadArgs = serde_json::from_value(v)' what_is_asked_must_be_as_the_tool_takes_it
# AK74 a cut text does not say so
f '"cut": kept != some}' '"cut": some.is_empty()}' a_text_file_and_its_lines_are_given
# AK75 it is longer once written into the answer
f 'while long(&kept) > GIVE_MAX {' 'while long(&kept) > GIVE_MAX && kept.len() > GIVE_MAX {' a_text_file_and_its_lines_are_given
# AK76 the error tells the path
f 'json!({"error": no.code()})' 'json!({"error": no.code(), "at": root})' a_way_out_of_the_folder_is_refused
# One message, from the first request to the answer (crates/aibd/src/api_seat/letter.rs).
r() { python3 -I scripts/knife.py crates/aibd/src/api_seat/letter.rs "$1" "$2" --expect-fail "api_seat::letter::tests::$3" \
        -- cargo test -p aibd --locked --lib "api_seat::letter::tests::$3"; }
# AK77 the last request offers tools too
r 'round == ROUNDS,' 'round > ROUNDS,' it_may_look_at_files_and_must_answer_in_the_end
# AK78 every tool asked for is done
r 'if i < CALLS {' 'if i < CALLS * 2 {' what_tools_give_has_an_end
# AK79 files go along without an end
r 'if given + text.len() > GIVEN_MAX {' 'if given.min(0) + text.len() > GIVEN_MAX {' what_tools_give_has_an_end
# AK80 only the last request counts for a message's part
r 'd.cost_micro.saturating_add(need) > l.cap / PART' 'need > l.cap / PART' one_message_costs_at_most_a_tenth_of_the_month
# AK81 a message may take the whole month
r '> l.cap / PART {' '> l.cap / PART * PART {' one_message_costs_at_most_a_tenth_of_the_month
# AK82 it goes on for ever
r 'if wire.since().saturating_sub(begun) >= TIME_MAX {' 'if wire.since().saturating_sub(begun) >= TIME_MAX * 9 {' it_ends_after_ten_minutes
# AK83 what may have been paid for is sent again
r 'if !r.may_again() ||' 'if matches!(r.said, Said::Text { .. }) ||' only_what_surely_cost_nothing_is_sent_again
# AK84 it is tried without end
r '|| n == AGAIN {' '|| n == AGAIN * 9 {' only_what_surely_cost_nothing_is_sent_again
# AK85 it is not said that the cost is a guess
r 'd.estimated |= s.how == How::Estimated;' 'd.estimated |= s.how == How::Stopped;' only_what_surely_cost_nothing_is_sent_again
# AK86 what it cost is not told
r 'd.cost_micro = d.cost_micro.saturating_add(s.cost_micro);' 'd.cost_micro = s.cost_micro;' it_may_look_at_files_and_must_answer_in_the_end
