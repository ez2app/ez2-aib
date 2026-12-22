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
v '        i.check()?;' '' a_key_with_no_cap_is_neither_kept_nor_read
# AK3 two keys of one id
v 'if !seen.insert(&k.id) {' 'if !seen.insert(&k.id) && k.label.is_empty() {' an_index_that_is_not_whole_gives_nothing_and_is_left_as_it_is
# AK4 an index others may read is used
v 'if !crate::sealed_key::opened_private(&m, p) {' 'if !m.is_file() {' an_index_others_can_read_or_a_link_is_refused
# AK5 a message goes out with no cap
m 'cap.filter(|c| *c > 0)' 'cap.or(Some(9))' no_cap_sends_nothing
# AK6 what is still out is not counted
m '.fold(self.settled_micro, |a, h| a.saturating_add(h.hold_micro))' '.fold(self.settled_micro, |a, _| a)' $CAP
# AK7 the last millionth of the cap cannot be used
m 'if hold_micro > left {' 'if hold_micro >= left {' $CAP
# AK8 past the cap
m 'if hold_micro > left {' 'if hold_micro > cap {' $CAP
# AK9 read outside the lock: two get the last of it
m '        let mut b = self.book(used)?;' '        drop(_one); let mut b = self.book(used)?; std::thread::sleep(std::time::Duration::from_millis(50));' two_at_once_do_not_both_get_the_last_of_it
# AK10 a cost that is not known is nothing
m 'End::Unknown => (h.hold_micro, How::Estimated, None),' 'End::Unknown => (0, How::Estimated, None),' $KNOWN
# AK11 nothing for a model that costs is believed
m 'Some(0) if paid && !idle => End::Unknown,' 'Some(0) if paid && idle => End::Unknown,' $KNOWN
# AK12 work not told is taken as none
m '== Some(0);' '.unwrap_or(0) == 0;' $KNOWN
# AK13 another company's key is not seen
m '== Some(true) {' '== None {' $KNOWN
# AK14 a cost above the hold is cut to it
m '=> (c, How::Reported, Some(Pause::OverHold)),' '=> (h.hold_micro, How::Reported, Some(Pause::OverHold)),' a_cost_above_the_hold_is_counted_as_it_is_and_stops_the_key
# AK15 and the key goes on
m '=> (c, How::Reported, Some(Pause::OverHold)),' '=> (c, How::Reported, None),' a_cost_above_the_hold_is_counted_as_it_is_and_stops_the_key
# AK16 a part of a millionth is dropped
m 'Some(n.saturating_add(u64::from(more)))' 'Some(n.saturating_add(u64::from(more && n > 1)))' dollars_are_rounded_up_to_a_millionth
# AK17 what was out when aibd stopped is given back
m 'let whole = h.hold_micro;' 'let whole = h.hold_micro.min(0);' what_was_out_when_aibd_stopped_is_counted_whole
# AK18 a clock set back starts the month again
m 'if month > self.month.as_str() {' 'if month != self.month.as_str() {' $MONTH
# AK19 last month's message is counted in this one
m 'if h.month == self.month {' 'if !h.month.is_empty() {' $MONTH
# AK20 a book taken away is a new one
m 'return if used {' 'return if used && self.path.exists() {' $BOOK
# AK21 a book of another version is read
m '.filter(|b| b.v == BOOK_V)' '.filter(|b| b.v >= BOOK_V)' $BOOK
# AK22 it goes out though the hold could not be written
m 'write_private_file(&self.path, &bytes).map_err(|_| SpendNo::BookUnread)?;' 'write_private_file(&self.path, &bytes).ok();' $BOOK
# AK23 near the cap is told every time
m 'a.warned |= near;' 'a.warned |= near && cap == 0;' near_the_cap_is_told_once_a_month
# AK24 a key that can change other keys
l 'Some(true) => return Err(NotAuto::Management),' 'Some(true) => {}' $HELD
# AK25 no limit at the provider is taken as one
l 'Value::Null => return Err(NotAuto::NoLimit),' 'Value::Null => cap,' $HELD
# AK26 a limit above the cap
l 'if limit > cap {' 'if limit > cap.saturating_add(1) {' $HELD
# AK27 one that starts again each day
l 'if s == "monthly" => {}' 'if s != "weekly" => {}' $HELD
# AK28 what it costs at other companies is not looked at
l '> 0 {' '> cap {' $HELD
# AK29 too little left there
l '|| money(left)? < need {' '|| money(left)? == 0 {' $HELD
# AK30 a price that is not told is read as one
p '    if !digits(whole) ||' '    let whole = whole.trim_start_matches("-"); if !digits(whole) ||' a_price_is_read_exactly_or_not_at_all
# AK31 a fee that is not known is passed over
p '&& fee != Some(0) {' '&& fee.is_none() {' $ODD
# AK32 the price for longer messages is passed over
p 'dearest(o.as_object()?, m)?;' 'o.as_object()?;' the_dearest_of_each_fee_is_what_counts
# AK33 a model that makes pictures
p 'if out.len() != 1 ||' 'if out.is_empty() ||' $ODD
# AK34 the most is rounded down
p 'pico.div_ceil(1_000_000)' '(pico / 1_000_000)' the_most_a_message_can_cost_is_rounded_up
# AK35 any price will do
c '            "max_price": model.max_price(),' '' a_request_states_its_price_and_holds_for_its_own_bytes
# AK36 held for less than is sent
c 'most_micro(bytes.len(),' 'most_micro(bytes.len() / 2,' a_request_states_its_price_and_holds_for_its_own_bytes
# AK37 a time-out is free, and is sent again
c 'Some(6 | 7 | 35 | 60)' 'Some(6 | 7 | 28 | 35 | 60)' $FREE
# AK38 no connection is charged
c 'Some(6 | 7 | 35 | 60)' 'Some(6 | 35 | 60)' $FREE
# AK39 an answer that cannot be read is free
c '        return no(Why::Unknown, End::Unknown);' '        return no(Why::Unknown, End::NotSent);' $FREE
# AK40 a cost told with a refusal is not counted
c 'usage.map_or(End::NotSent, |u| end_of(Some(u), paid))' 'usage.map_or(End::NotSent, |_| End::NotSent)' one_turned_away_is_free_unless_it_says_otherwise
# AK41 an error inside a good answer is taken as said
c '|| there("/choices/0/error") {' '|| there("/choices/9/error") {' an_error_inside_a_good_answer_is_an_error
# AK42 what was paid for is sent again
c 'self.end == End::NotSent && matches!' 'self.end != End::Unknown && matches!' one_turned_away_is_free_unless_it_says_otherwise
# AK43 an answer that was cut does not say so
c 'cut: more || text.len() < all.len(),' 'cut: more,' an_answer_is_its_text_and_says_when_it_was_cut
