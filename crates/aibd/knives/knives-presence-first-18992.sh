#!/usr/bin/env bash
# aib-knives: os=any
# PFK1–PFK7 (18992 12-09; r9, Andy 12-09「也要注意沒有生物辨識的用戶」, 5b560): an owner check that
# cannot show its window now (Windows without Hello, a Mac not now / not enrolled / none) is refused
# with that word before the gate counts it or a no starts the cool-down. Each, broken, turns its own
# test red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ok() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" \
  --expect-fail owner_ok::tests::an_owner_check_that_cannot_ask_now_is_refused_before_the_gate \
  -- cargo test -p aibd --locked --lib owner_ok::tests::an_owner_check_that_cannot_ask_now_is_refused_before_the_gate; }
tp() { python3 -I scripts/knife.py crates/aibd/src/touch.rs "$1" "$2" \
  --expect-fail touch::tests::a_presence_says_it_cannot_ask_without_a_window \
  -- cargo test -p aibd --locked --lib touch::tests::a_presence_says_it_cannot_ask_without_a_window; }
# PFK1 a check that cannot ask now reaches the gate (reason: not_ready_counted)
ok '        if let Err(why) = self.presence.ready_now() {' '        if let Err(why) = self.presence.ready_now().or(Ok::<(), &str>(())) {'
# PFK2 the gesture's readiness not read before the gate (reason: gesture_not_read)
tp '        (self.ready)() // the reading every ask makes first' '        Ok::<(), ()>(()).or((self.ready)()) // the reading every ask makes first'
# PFK3 a key device's readiness not read (reason: key_device_not_read)
tp '        self.dev.ready_now(&self.key.blob)' '        self.dev.ready_now(&self.key.blob).or(Ok(()))'
# PFK4 a swappable key's readiness not read (reason: swap_device_not_read)
tp '        self.with(KeyPresence::ready_now)?' '        self.with(KeyPresence::ready_now)?.or(Ok(()))'
# PFK5 a list that cannot ask now reaches the gate (afb95 L2; reason: not_ready_batch_counted)
python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs '        if let Err(w) = self.presence.ready_now() {' '        if let Err(w) = self.presence.ready_now().or(Ok::<(), &str>(())) {' \
  --expect-fail owner_ok::tests::a_batch_that_cannot_ask_now_is_refused_before_the_gate \
  -- cargo test -p aibd --locked --lib owner_ok::tests::a_batch_that_cannot_ask_now_is_refused_before_the_gate
mac() { python3 -I scripts/knife.py crates/aibd/src/touch.rs "$1" "$2" \
  --expect-fail touch::tests::the_mac_reading_says_ready_only_where_it_can_sign \
  -- cargo test -p aibd --locked --lib touch::tests::the_mac_reading_says_ready_only_where_it_can_sign; }
# PFK6 the Mac's reading stricter than its signing: Touch ID / password refused (afb95 L1; reason: ready_mac_refused)
mac '    crate::owner_probe::route(now).map(|_| ())' '    crate::owner_probe::route(now).and(Err::<(), &str>("owner_check_none"))'
# PFK7 the Mac's reading looser: not now / not enrolled / none let through (afb95 L1; reason: unready_mac_passed)
mac '    crate::owner_probe::route(now).map(|_| ())' '    crate::owner_probe::route(now).map(|_| ()).or(Ok(()))'
echo "knives-presence-first: 全咬"
