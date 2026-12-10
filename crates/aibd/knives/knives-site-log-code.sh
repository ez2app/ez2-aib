#!/usr/bin/env bash
# aib-knives: os=any
# LC1-LC13: a site seat's reading goes to the customer entry with the entry's own code for the seat's
# one site, matched by domain and never guessed; the AI sees its seat's code; a log that is empty or
# was not read never looks like "no errors". Broken, its test turns red. Run from the repo root.
set -eo pipefail
set -eu
umask 022
k() { python3 -I scripts/knife.py crates/aibd/src/site_seat.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# LC1 a name that only ends like the seat's domain matches
k '        if hosts_of(&r["hosts"]).ok_or(MAP_UNREAD)?.contains(&domain) {' \
  '        if hosts_of(&r["hosts"]).ok_or(MAP_UNREAD)?.iter().any(|h| h.ends_with(domain)) {' \
  the_entrys_code_is_the_one_site_at_the_seats_domain
# LC2 a row whose domains cannot be read is passed over
k '        if hosts_of(&r["hosts"]).ok_or(MAP_UNREAD)?.contains(&domain) {' \
  '        if hosts_of(&r["hosts"]).unwrap_or_default().contains(&domain) {' \
  the_entrys_code_is_the_one_site_at_the_seats_domain
# LC3 of two sites at the domain the first is taken
k '        _ => Err(MAP_MANY),' \
  '        [first, ..] => Ok(first.to_owned()),' \
  the_entrys_code_is_the_one_site_at_the_seats_domain
# LC4 a list the host ended with an error is used
k '    if ran.rc != Some(0) {' \
  '    if ran.rc.is_none() {' \
  the_entrys_code_is_the_one_site_at_the_seats_domain
# LC5 the record's `a,b` is one name
k "        Value::String(s) => Some(s.split(',').collect())," \
  "        Value::String(s) => Some(s.split(',').take(1).collect())," \
  the_entrys_code_is_the_one_site_at_the_seats_domain
# LC6 the entry is asked with the seat's code
k '    let there = ask.at(&code);' \
  '    let there = ask.at(if code.is_empty() { &code } else { &held.site });' \
  a_seats_reading_uses_the_entrys_code_and_shows_its_own
# LC7 the AI is shown the entry's code
k '    v["site"] = json!(held.site);' \
  '    v["site"] = json!(there.site());' \
  a_seats_reading_uses_the_entrys_code_and_shows_its_own
# LC8 an empty log says nothing about itself
k '    if matches!(ask, Ask::Logs { .. }) && v["done"] == true && empty {' \
  '    if matches!(ask, Ask::Logs { .. }) && v["done"] == true && empty && false {' \
  a_seats_reading_uses_the_entrys_code_and_shows_its_own
# LC9 a log that was not read is called empty
k '    if matches!(ask, Ask::Logs { .. }) && v["done"] == true && empty {' \
  '    if matches!(ask, Ask::Logs { .. }) && v["done"].is_boolean() && empty {' \
  a_seats_reading_uses_the_entrys_code_and_shows_its_own
# LC10 the AI's list is the entry's: every site of this computer's key
k '    if matches!(ask, Ask::List) {' \
  '    if matches!(ask, Ask::List) && false {' \
  a_seats_reading_uses_the_entrys_code_and_shows_its_own
# LC11 the push's time does not reach the AI
k '                "pushed_at",' \
  '                "pushed_at_",' \
  answers_are_narrowed_and_masked
# LC12 another customer's list is used
k '        return Err(MAP_OTHER);' \
  '        let _ = MAP_OTHER;' \
  the_entrys_code_is_the_one_site_at_the_seats_domain
# LC13 a log line's path gives the AI the entry's code
k '    let hide: Vec<&str> = hide.iter().copied().chain([code.as_str()]).collect();' \
  '    let hide: Vec<&str> = hide.iter().copied().chain([code.as_str()]).take(0).collect();' \
  a_seats_reading_uses_the_entrys_code_and_shows_its_own
echo "knives-site-log-code: all bite"
