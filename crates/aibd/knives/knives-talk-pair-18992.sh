#!/usr/bin/env bash
# aib-knives: os=unix
# XA1–XA5 (seat_send.rs; 18992 12-18; r46 DESIGN-msg-need-wake r2 §1 A6, MN9): two seats stopped
# at the round limit are a slot-1 card; 繼續 (talk_pair_resume) lets that pair send again and
# takes the card off; a pair not stopped is never resumed; a person typing to one of them takes
# the card off. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xa() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_send::tests::$3"; }
# XA1 (MN9) a stopped pair has no card
xa '            self.pair_stopped.entry(pair).or_insert_with(unix_now);' \
   '            let _ = (&pair, unix_now);' a_stopped_pair_is_a_card_and_resume_lets_it_send_again
# XA2 (MN9) 繼續 leaves the rounds: the pair stays stopped
xa $'        self.rounds.remove(&pair);\n        true\n' $'        let _ = &pair;\n        true\n' a_stopped_pair_is_a_card_and_resume_lets_it_send_again
# XA3 (MN9) 繼續 on a pair that is not stopped counts as done
xa '        if self.pair_stopped.remove(&pair).is_none() {' \
   '        if self.pair_stopped.remove(&pair).is_none() && pair.0.is_empty() {' a_stopped_pair_is_a_card_and_resume_lets_it_send_again
# XA4 (MN9) a person typing to one of them leaves the card
xa '        self.pair_stopped.retain(|(a, b), _| a != seat && b != seat);' \
   '        self.pair_stopped.retain(|(a, b), _| a != seat || b != seat);' a_stopped_pair_is_a_card_and_resume_lets_it_send_again
# XA5 (MN9) a card id of the same seat twice is read as a pair
xa '    (it.next().is_none() && seat(a) && seat(b) && a != b && since.parse::<i64>().is_ok())' \
   '    (it.next().is_none() && seat(a) && seat(b) && since.parse::<i64>().is_ok())' a_stopped_pair_is_a_card_and_resume_lets_it_send_again
