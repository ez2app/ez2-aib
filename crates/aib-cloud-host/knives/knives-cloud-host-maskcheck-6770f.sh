#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# MC1-MC12 (6770f 12-04, PLAN ct-mask-silent-fail r1; Andy 20:0x 甲): the host's root measures every site CT
# from outside and writes the verdict down; a CT with no hook line, gone, or unmasked is a failure, not silence;
# the snippet always exits 0; only the mask's own snippet is not drift. Each knife must turn its test red.
# Run from the repo root.
set -euo pipefail
mc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/maskcheck.rs "$1" "$2" \
         --expect-fail "maskcheck::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "maskcheck::tests::$3"; }
mm() { python3 -I scripts/knife.py crates/aib-cloud/src/mask.rs "$1" "$2" \
         --expect-fail "maskcheck::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "maskcheck::tests::$3"; }
ms() { python3 -I scripts/knife.py crates/aib-cloud/src/site.rs "$1" "$2" \
         --expect-fail "tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "tests::$3"; }
# MC1 a CT whose configuration is gone is measured as if it were there
mc '        return Verdict::Fail("ct_missing");' \
   '        return Verdict::Stopped;' a_ct_without_the_hook_or_gone_is_a_failure_not_silence
# MC2 a CT without the hook line is measured anyway (f163c r0 L1)
mc '        return Verdict::Fail("hook_missing");' \
   '        return Verdict::Masked(1);' a_ct_without_the_hook_or_gone_is_a_failure_not_silence
# MC3 a hook line under a snapshot counts as the CT's own
mc "        .take_while(|l| !l.starts_with('['))" \
   "        .take_while(|l| !l.is_empty() || l.is_empty())" a_ct_without_the_hook_or_gone_is_a_failure_not_silence
# MC4 a status other than stopped or running is taken as running
mc '        Ok("status: stopped") => return Verdict::Stopped,' \
   '        Ok("status: stopped") | Ok("weird") => return Verdict::Stopped,' measured_by_the_host_masked_unmasked_and_stopped
# MC5 the user namespaces are not read and tried (an open CT passes)
mc '        Err(why) => Verdict::Fail(code_of(&why)),' \
   '        Err(_why) => Verdict::Masked(covers),' measured_by_the_host_masked_unmasked_and_stopped
# MC6 removed sites are measured (ct_missing forever)
mc '            if rec.get("removed").is_some()' \
   '            if rec.get("removed").is_some() && false' which_cts_records_and_hooked_configs_not_removed_or_archived
# MC7 a CT that carries only the snippet is not measured
mc '            if fs::read_to_string(e.path()).is_ok_and(|c| has_hook_line(&c) || has_hookscript(&c)) {' \
   '            if fs::read_to_string(e.path()).is_ok_and(|c| has_hook_line(&c) || (false && has_hookscript(&c))) {' which_cts_records_and_hooked_configs_not_removed_or_archived
# MC8 a link where the CT's folder goes is written through
mc '            Ok(m) if m.file_type().is_dir() => Ok(()),' \
   '            Ok(m) if m.file_type().is_dir() || m.file_type().is_symlink() => Ok(()),' the_result_is_one_line_in_a_real_folder_and_status_reads_it
# MC9 the snippet fails a start when a step fails (f163c r0 L2: 甲 would become 乙)
mm 'esac\nexit 0\n";' \
   'esac\nexit 1\n";' the_snippet_always_exits_0_and_takes_only_a_number
# MC10 the mask's own snippet is drift (every site CT would be red once it is installed)
ms '        if k == "hookscript" && crate::mask::hookscript_ok(v) {' \
   '        if k == "hookscript" && false && crate::mask::hookscript_ok(v) {' s6_each_drift_is_named
# MC11 a CT carrying a snippet that is gone is measured as usual (f163c r1 L1: it would not start again)
mc '        (true, None) => Some(Verdict::Fail("snippet_missing")),' \
   '        (true, None) => None,' the_snippet_always_exits_0_and_takes_only_a_number
# MC12 running CTs with neither a record nor a hook are not measured (ebab8 20:11, f163c r1 L2)
mc '    let mut out: BTreeSet<u32> = running.iter().copied().collect();' \
   '    let mut out: BTreeSet<u32> = running.iter().copied().filter(|_| false).collect();' which_cts_records_and_hooked_configs_not_removed_or_archived
