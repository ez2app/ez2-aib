#!/usr/bin/env bash
# aib-knives: os=unix
# CW1–CW12 (afb95 N5, 9ad07 12-16 the other cuts): what the owner reads before the finger is
# whole or refused at each place — a SIGN's rehearsal env / receipt, a shared program's real /
# review, its parameter names, a staging refusal code — never cut. Two at each place: the cut
# comes back, and one off at the most. Run from the repo root.
set -euo pipefail
umask 022
pk() { python3 -I scripts/knife.py crates/aib-consent/src/prepare.rs "$1" "$2" \
  --expect-fail "prepare::tests::$3" \
  -- cargo test -p aib-consent --locked --lib "prepare::tests::$3"; }
# CW1 the rehearsal env cut again (red on long_env_shown)
pk '    let env = whole(&r.env, aib_signlint::REHEARSAL_ENV_MAX)' \
   '    let env = Some(plain(&r.env, aib_signlint::REHEARSAL_ENV_MAX))' \
   a_rehearsal_env_is_shown_whole_or_refused
# CW2 the rehearsal env one short (red on env_cut)
pk '    let env = whole(&r.env, aib_signlint::REHEARSAL_ENV_MAX)' \
   '    let env = whole(&r.env, aib_signlint::REHEARSAL_ENV_MAX - 1)' \
   a_rehearsal_env_is_shown_whole_or_refused
# CW3 the rehearsal receipt cut again (red on long_receipt_shown)
pk '    let receipt = whole(&r.receipt, aib_signlint::REHEARSAL_RECEIPT_MAX)' \
   '    let receipt = Some(plain(&r.receipt, aib_signlint::REHEARSAL_RECEIPT_MAX))' \
   a_rehearsal_receipt_is_shown_whole_or_refused
# CW4 the rehearsal receipt one short (red on receipt_cut)
pk '    let receipt = whole(&r.receipt, aib_signlint::REHEARSAL_RECEIPT_MAX)' \
   '    let receipt = whole(&r.receipt, aib_signlint::REHEARSAL_RECEIPT_MAX - 1)' \
   a_rehearsal_receipt_is_shown_whole_or_refused
# CW5 a shared program's path cut again (red on long_real_shown)
pk '    let real = whole(real, PROGRAM_SHOWN_MAX)' \
   '    let real = Some(plain(real, PROGRAM_SHOWN_MAX))' \
   a_shared_programs_path_is_shown_whole_or_refused
# CW6 a shared program's path one short (red on real_cut)
pk '    let real = whole(real, PROGRAM_SHOWN_MAX)' \
   '    let real = whole(real, PROGRAM_SHOWN_MAX - 1)' \
   a_shared_programs_path_is_shown_whole_or_refused
# CW7 a shared program's review cut again (red on long_review_shown)
pk '    let review = whole(review, PROGRAM_SHOWN_MAX)' \
   '    let review = Some(plain(review, PROGRAM_SHOWN_MAX))' \
   a_shared_programs_review_is_shown_whole_or_refused
# CW8 a shared program's review one short (red on review_cut)
pk '    let review = whole(review, PROGRAM_SHOWN_MAX)' \
   '    let review = whole(review, PROGRAM_SHOWN_MAX - 1)' \
   a_shared_programs_review_is_shown_whole_or_refused
# CW9 a parameter name cut again (red on long_key_shown)
pk 'whole(k, PARAM_KEY_SHOWN_MAX)' \
   'Some(plain(k, PARAM_KEY_SHOWN_MAX))' \
   a_parameter_name_is_shown_whole_or_refused
# CW10 a parameter name one short (red on key_cut)
pk 'whole(k, PARAM_KEY_SHOWN_MAX)' \
   'whole(k, PARAM_KEY_SHOWN_MAX - 1)' \
   a_parameter_name_is_shown_whole_or_refused
# CW11 a refusal code cut again (red on long_code_said)
pk '    let Some(why) = whole(r.code, REFUSAL_CODE_MAX) else {' \
   '    let Some(why) = Some(plain(r.code, REFUSAL_CODE_MAX)) else {' \
   a_refusal_code_is_said_whole_or_refused
# CW12 a refusal code one short (red on code_cut)
pk '    let Some(why) = whole(r.code, REFUSAL_CODE_MAX) else {' \
   '    let Some(why) = whole(r.code, REFUSAL_CODE_MAX - 1) else {' \
   a_refusal_code_is_said_whole_or_refused
