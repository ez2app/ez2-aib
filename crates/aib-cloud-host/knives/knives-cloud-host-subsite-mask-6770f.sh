#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SM1-SM10 (6770f 12-01; SM9 f163c 40349f2dca M1, SM10 N1; DISPATCH-jiangneng-subsites-parallel-216d5-1201, ct-mask2 in site create): the limits step
# writes the mask's hook line only with the wrapper in place and reads every mask setting back; the first start is
# followed by the hook's verdict, the files inside read back and the namespace limit; nothing is made reachable (DNS,
# entry) from a CT that is not masked. Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sitecreatecmd.rs "$1" "$2" --expect-fail "sitecreatecmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "sitecreatecmd::tests::$3"; }
sm() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sitemaskcmd.rs "$1" "$2" --expect-fail "sitemaskcmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "sitemaskcmd::tests::$3"; }
ms() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sitemaskcmd.rs "$1" "$2" --expect-fail "sitecreatecmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "sitecreatecmd::tests::$3"; }
mc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/maskcmd.rs "$1" "$2" --expect-fail "maskcmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "maskcmd::tests::$3"; }
# SM1 no recheck before the DNS and the entry
sc '        if matches!(step, CreateStep::Dns | CreateStep::Edge) {' \
   '        if false && matches!(step, CreateStep::Dns | CreateStep::Edge) { // knife' \
   an_unmasked_ct_is_not_made_reachable
# SM2 the hook line is written without its wrapper on the host
sc '    crate::sitemaskcmd::wrapper_in_place(runner).map_err(|e| format!("limits_failed: {e}"))?;' \
   '    let _ = crate::sitemaskcmd::wrapper_in_place(runner); // knife' \
   no_hook_wrapper_on_the_host_undoes_the_opening
# SM3 nothing done inside after the first start
sc '                .and_then(|()| crate::sitemaskcmd::apply_in_ct(runner, spec.ct, &spec.code)),' \
   '                .and(Ok(())), // knife' \
   a_start_the_hook_did_not_mask_is_undone
# SM4 mask settings the host does not show are not named
sc '    keys.extend(mask_keys.iter().map(String::as_str));' \
   '    let _ = &mask_keys; // knife' \
   mask_settings_that_did_not_take_are_undone
# SM5 an open namespace limit passes
ms '    match mask::userns_closed(Some(&userns)) {' \
   '    match mask::userns_closed(Some("0")) { // knife' \
   an_unmasked_ct_is_not_made_reachable
# SM6 a file inside that reads back otherwise passes
sm '        if back != *text {' \
   '        if back != *text && false { // knife' \
   the_files_inside_must_read_back
# SM7 a platform file still there passes
sm '            "yes" => return Err(format!("mask_files_not_written: {path} is still there")),' \
   '            "yes" => {} // knife' \
   the_files_inside_must_read_back
# SM8 a second hook line is kept
sm '        } else if !line.starts_with("lxc.hook.mount:") {' \
   '        } else { // knife' \
   the_hook_line_is_written_once_in_the_main_section
# SM9 the placeholder address is written to a CT whose net0 has none
sc '        .filter(|f| f.key != "lxc.hook.mount" && !f.value.contains(MASK_PLACEHOLDER_MAC))' \
   '        .filter(|f| f.key != "lxc.hook.mount") // knife' \
   a_net0_without_hwaddr_never_gets_the_placeholder
# SM10 the entry step is not held back by the recheck
sc '        if matches!(step, CreateStep::Dns | CreateStep::Edge) {' \
   '        if matches!(step, CreateStep::Dns) { // knife' \
   an_unmasked_ct_gets_no_entry
# SM11-SM13 (6770f 12-02, create r8 rc 33 mask_userns_open): the hook sets the CT's own user-namespace limit at
# every start; the host reads it back and has an unprivileged user try (3e53b, c2f0b: refused by the limit, not
# a missing program).
# SM11 a user namespace made by an unprivileged user passes
sm '    match mask::userns_try_refused(Some(&tried)) {' \
   '    match mask::userns_try_refused(Some("refused")) { // knife' \
   the_user_namespace_limit_is_read_back_and_tried
# SM12 the try is not the one that tries
sm '        .run(&in_ct(ct, &["sh", "-c", mask::USERNS_TRY]))' \
   '        .run(&in_ct(ct, &["sh", "-c", "echo refused"])) // knife' \
   the_user_namespace_limit_is_read_back_and_tried
# SM13 the hook writes another limit than 0
mc '    fs::write(limit, "0\n").map_err(|e| format!("userns limit: {e}"))?;' \
   '    fs::write(limit, "1\n").map_err(|e| format!("userns limit: {e}"))?; // knife' \
   the_userns_limit_is_written_as_0_and_read_back
