#!/usr/bin/env bash
# aib-knives: os=any
# LC1-LC12 (LC1, LC2, LC3, LC11 anchored again on entry_match, 18992 12-11; same breaks): a site seat's reading goes to the customer entry with the entry's own code for the seat's
# one site, matched by domain and never guessed; the AI sees its seat's code; a log that is empty or
# was not read never looks like "no errors". Broken, its test turns red. Run from the repo root.
# LC6-LC9 and LC12 retired with seat_read (18992 12-11, DESIGN-site-seat-read-by-card r4/r5: a seat reads on its card,
# no entry code; the entry code is now the backup's only): what they kept is kept by RB knives in
# knives-site-read-by-card-18992.sh.
set -eo pipefail
set -eu
umask 022
k() { python3 -I scripts/knife.py crates/aibd/src/site_seat.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# LC1 a name that only ends like the seat's domain matches
k '            .contains(&domain)' \
  '            .iter().any(|h| h.ends_with(domain))' \
  the_entrys_code_is_the_one_site_at_the_seats_domain
# LC2 a row whose domains cannot be read is passed over
k '            .ok_or(Miss::Unread(Unread::OddHosts, Some(i)))?' \
  '            .or(Some(Vec::new())).ok_or(Miss::Unread(Unread::OddHosts, Some(i)))?' \
  the_entrys_code_is_the_one_site_at_the_seats_domain
# LC3 of two sites at the domain the first is taken
k '        _ => Err(Miss::Read(MAP_MANY)),' \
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
# LC10 the push's time does not reach the AI
k '                "pushed_at",' \
  '                "pushed_at_",' \
  answers_are_narrowed_and_masked
# LC11 another customer's list is used
k '        return Err(Miss::Read(MAP_OTHER));' \
  '        let _ = MAP_OTHER;' \
  the_entrys_code_is_the_one_site_at_the_seats_domain
echo "knives-site-log-code: all bite"
