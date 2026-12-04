#!/usr/bin/env bash
# aib-knives: os=macos   # consent_run is macOS only (the approval agent is a LaunchAgent)
# AU1–AU5 (6770f 12-05, 3e53b SPEC-consent-auth-field-3e53b-1205): the done record says how the
# owner was asked: never `biometry` unless the method record names the key in use, both times
# kept, the window's words and a no's reason kept. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
fr() { python3 -I scripts/knife.py crates/aibd/src/consent_run.rs "$1" "$2" \
  --expect-fail "consent_run::tests::$3" \
  -- cargo test -p aibd --locked --lib "consent_run::tests::$3"; }
fc() { python3 -I scripts/knife.py crates/aib-consent/src/auth.rs "$1" "$2" \
  --expect-fail "auth::tests::$3" \
  -- cargo test -p aib-consent --locked --lib "auth::tests::$3"; }
# AU1 a key not named by the method record is written as the fingerprint only
fr '        _ => auth::SE_UNKNOWN,' \
   '        _ => auth::SE_BIOMETRY,' \
   how_is_biometry_only_when_the_record_names_this_key
# AU2 the record's method is written as biometry whatever the key takes
fc '            "method": self.how.method,' \
   '            "method": "biometry",' \
   a_key_that_takes_the_password_is_never_written_as_biometry
# AU3 the time the system was asked is not kept
fr '        let asked_ms = auth::now_ms();' \
   '        let asked_ms = 0_u64;' \
   what_runs_is_the_bytes_shown_even_when_the_file_changes_after
# AU4 a no keeps no reason
fr '                error: got.as_ref().err().map(|w| (*w).to_owned()),' \
   '                error: got.as_ref().err().map(|_| String::new()),' \
   a_no_is_recorded_with_how_and_why
# AU5 the sha of something other than the window's words
fr '                prompt_sha16: auth::sha16(shown.as_bytes()),' \
   '                prompt_sha16: auth::sha16(sha.as_bytes()),' \
   what_runs_is_the_bytes_shown_even_when_the_file_changes_after
# AU6 (3e53b L1) the note made with another key is taken for the key in use
fr '        if *sha == crate::owner_method::sha256_hex(public) {' \
   '        if !sha.is_empty() {' \
   how_is_biometry_only_when_the_record_names_this_key
