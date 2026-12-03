#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# AS1-AS4 (c2f0b 12-03; 216d5 N2, ebab8 12-03 11:32 d): an archive plan's domain and days are its ninth line, so the
# plan id the owner signs covers what the card says, and root carries the archive out only as signed. Each knife must
# turn its own test red. Run from the repo root.
set -eo pipefail
set -eu
t() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" \
         --expect-fail "$4::tests::$5" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4::tests::$5"; }
# AS1 the archive plan is stored without its days
t site_operation_dispatch.rs '        retention_days: (action == "archive").then_some(RETENTION_DAYS),' \
   '        retention_days: None,' \
   site_operation_dispatch an_archive_plan_signs_its_domain_and_days
# AS2 the plan text (the plan id) leaves the days out
t site_operation_dispatch.rs '            (Some(d), Some(r), _) => t.push_str(&format!("{d} {r}\n")),' \
   '            (Some(d), Some(_r), _) => t.push_str(&format!("{d}\n")),' \
   site_operation_dispatch an_archive_plan_signs_its_domain_and_days
# AS3 root does not hold the signed days to the archive's own
t site_operation_worker.rs '        && s.retention_days.map(u64::from) == Some(crate::site_archive::RETAIN_DAYS)' \
   '        && true' \
   site_operation_worker an_archive_plan_is_carried_out_only_as_signed
# AS4 root does not look at the signed line at all (a changed domain is archived)
t site_operation_worker.rs '            if !archive_as_signed(&s, &row.domain) {' \
   '            if false && !archive_as_signed(&s, &row.domain) {' \
   site_operation_worker a_site_whose_domain_changed_is_not_archived
echo "AS1-AS4 bit"
