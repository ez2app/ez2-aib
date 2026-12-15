#!/usr/bin/env bash
# aib-knives: os=unix
# DQ1–DQ8 (18992 12-15; 9ad07 q_18332456; afb95 REVIEW-diskclean-delivered M1 12-16): disk-clean's
# delivered builds. A build in ~/wt.noindex/r40-builds past seven days is listed; a newer one,
# another kind of entry, the .sha256 beside a build and the newest two aibd-before-* are not, nor
# a build that by its content is the installed one, a listed preview's or a running one; a
# preview list that cannot be read lists no build. No rule lists a bundle (its class is gone:
# nothing to cut; the test asserts every rule). os=unix: the fixture sets file times and paths.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/disk_clean.rs
# the test names written out: the knife contract reads only $1..$9
d() { python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs "$1" "$2" \
  --expect-fail disk_clean::tests::a_delivered_build_is_listed_after_seven_days_and_never_a_bundle_or_one_in_use \
  -- cargo test -p aibd --locked --lib disk_clean::tests::a_delivered_build_is_listed_after_seven_days_and_never_a_bundle_or_one_in_use; }
# DQ1 a build within seven days listed (reason: build_in_use_listed)
d '        Rel::Delivered => DELIVERED_SECS,' '        Rel::Delivered => DELIVERED_SECS / 14,'
# DQ2 the .sha256 beside a build listed (reason: delivered_rule)
d '                        && !name.ends_with(".sha256")' '                        && !name.ends_with(".sha256x")'
# DQ3 the newest two aibd-before-* listed (reason: delivered_rule)
d '                newest_n(&before, 2)' '                newest_n(&before, 0)'
# DQ4 the newest by time not kept (reason: delivered_rule)
d $'        .take(n)\n        .chain(by_time.into_iter().take(n))' $'        .take(n)\n        .chain(by_time.into_iter().take(n * 0))'
# DQ5 a build in use by its content listed (reason: build_in_use_listed)
d '                    Some(h) if in_use_shas.contains(&h) => Some("running"),' '                    Some(h) if in_use_shas.contains(&h) && h[0] == 7 && h[1] == 7 => Some("running"),'
# DQ6 a listed preview's build not read (reason: build_in_use_listed)
d '        files.extend(data.map(|d| d.join(crate::preview::DIR).join(id).join(stem)));' '        files.extend(data.map(|d| d.join(crate::preview::DIR).join(id).join(stem)).filter(|_| false));'
# DQ7 the installed build not read (reason: build_in_use_listed)
d '    files.extend(roots.aib_bin.as_ref().map(|b| b.join(stem)));' '    files.extend(roots.aib_bin.as_ref().map(|b| b.join(stem)).filter(|_| false));'
# DQ8 an unread preview list lists the builds (reason: unread_previews_listed)
d '    for id in roots.previews_live.as_ref()? {' '    for id in roots.previews_live.as_ref().unwrap_or(&Vec::new()) {'
