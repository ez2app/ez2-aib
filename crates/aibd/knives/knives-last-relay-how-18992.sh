#!/usr/bin/env bash
# aib-knives: os=any
# LH1–LH3 (18992 12-15; 9ad07: acct_list's last_relay says how / said as the account.relay
# event does): the book keeps how the last relay went, a rejoin says no handoff was read, a
# handoff says nothing more.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
# the test name written out: the knife contract reads only $1..$9
how() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::the_last_relay_says_how_it_went \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_last_relay_says_how_it_went; }
# LH1 every relay kept as a handoff (reason: how_not_kept)
how '"how": how.word(), "said": how.said(&tl)}),' '"how": RelayHow::Handoff.word(), "said": how.said(&tl)}),'
# LH2 a rejoin not said (reason: rejoin_not_said)
how 'RelayHow::Rejoined => Some(rejoin_said(to_label)),' 'RelayHow::Rejoined => Some(rejoin_said(to_label)).filter(|_| false),'
# LH3 a handoff said as a rejoin (reason: handoff_said_something)
how 'RelayHow::Handoff => None,' 'RelayHow::Handoff => Some(rejoin_said(to_label)),'
