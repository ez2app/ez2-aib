#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# HK (9ad07 12-10, customer ssh: each site's own ssh host key, DESIGN-site-container r3 §2b): a new key
# is neither the template's nor another site's, counts only when the running sshd shows it and nothing
# else, stays in the site's record, and a key two records name or a site that does not answer is never
# "its own". Each knife must turn its own test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# HK1 the template's key passes as a new one
k sitehostkey.rs 'before.iter().any(same) ||' 'before.iter().any(same) && false ||' \
  sitehostkey::tests::a_key_that_is_the_template_s_or_another_site_s_is_refused
# HK2 another site's key passes as a new one
k sitehostkey.rs '|| taken.iter().any(|t| t == new)' '|| taken.iter().any(|t| t == new) && false' \
  sitehostkey::tests::a_key_that_is_the_template_s_or_another_site_s_is_refused
# HK3 the running sshd is not asked whether it shows the new key
k sitehostkey.rs 'if shown(ct)? != new {' 'if shown(ct)? != new && false {' \
  sitehostkey::tests::a_key_the_running_sshd_does_not_show_is_not_recorded
# HK4 a script that stopped halfway is taken as done
k sitehostkey.rs 'Some("RC=0") => Ok(l),' 'Some("RC=0" | "RC=restart_failed") => Ok(l),' \
  sitehostkey::tests::a_key_the_running_sshd_does_not_show_is_not_recorded
# HK5 a key another site's record names too is the site's own
k sitehostkey.rs 'if others(records, code)?.iter().any(|k| k == key) {' \
  'if others(records, code)?.iter().any(|k| k == key) && false {' \
  sitehostkey::tests::a_key_two_records_name_is_nobody_s_own
# HK6 a site that does not answer has its own key
k sitehostkey.rs 'own(exec, records, code, vmid).unwrap_or(false)' 'own(exec, records, code, vmid).unwrap_or(true)' \
  sitehostkey::tests::no_answer_or_another_container_is_no_and_makes_nothing
# HK7 another container's number passes
k sitehostkey.rs '== Some(u64::from(vmid))' '== Some(u64::from(vmid) + 1)' \
  sitehostkey::tests::no_answer_or_another_container_is_no_and_makes_nothing
# HK8 the full record of a new site loses the key
k sitelive.rs 'crate::sitehostkey::carry(opening, &mut record);' 'let _ = crate::sitehostkey::carry; // knife' \
  sitelive::tests::the_customer_of_the_opening_owns_the_site
