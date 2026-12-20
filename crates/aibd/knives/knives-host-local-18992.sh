#!/usr/bin/env bash
# aib-knives: os=unix
# MH1–MH10 (host_sampler.rs, host_plugin.rs; 18992 12-18; 9ad07 12-18, Andy 「主機至少要有本機」):
# this machine is the host bar's first row in a preview and installed alike; it is the hosts
# file's local machine or one named `local`, read with no ssh (macOS / Linux: the same fixed
# loop by /bin/sh; Windows: aib-lease's sysinfo round in aibd's own process); a preview lists it
# alone. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
mw() { python3 -I scripts/knife.py crates/aibd/src/host_sampler.rs "$1" "$2" \
  --expect-fail host_sampler::tests::this_machine_is_read_without_ssh \
  -- cargo test -p aibd --locked --lib host_sampler::tests::this_machine_is_read_without_ssh; }
mo() { python3 -I scripts/knife.py crates/aibd/src/host_sampler.rs "$1" "$2" \
  --expect-fail host_sampler::tests::this_machines_own_round_reads_as_a_hosts \
  -- cargo test -p aibd --locked --lib host_sampler::tests::this_machines_own_round_reads_as_a_hosts; }
ms() { python3 -I scripts/knife.py crates/aibd/src/host_sampler.rs "$1" "$2" \
  --expect-fail host_sampler::tests::this_machines_shell_round_reads_as_a_hosts \
  -- cargo test -p aibd --locked --lib host_sampler::tests::this_machines_shell_round_reads_as_a_hosts; }
mp() { python3 -I scripts/knife.py crates/aibd/src/host_plugin.rs "$1" "$2" \
  --expect-fail host_plugin::tests::the_host_plugin_samples_only_while_a_page_looks_and_lists_hosts_by_name \
  -- cargo test -p aibd --locked --lib host_plugin::tests::the_host_plugin_samples_only_while_a_page_looks_and_lists_hosts_by_name; }
# MH1 the hosts file's local machine is not taken (red on local_not_the_files)
mw '        .find(|h| h.ssh == LOCAL)' '        .find(|h| h.ssh == LOCAL && h.name.is_empty())'
# MH2 no local machine in the file: no `local` row name (red on local_missing_without_entry)
mw $'            name: LOCAL.into(),\n            ssh: LOCAL.into(),' $'            name: String::new(),\n            ssh: LOCAL.into(),'
# MH3 the local shell runs other words than a test machine's (red on local_words_differ)
mw '    c.arg("-c").arg(REMOTE_LOOP);' '    c.arg("-c").arg(REMOTE_LOOP.trim_end_matches("done"));'
# MH4 the local machine is sampled over ssh too (red on local_sampled_by_ssh)
mw '    cfg.into_iter().filter(|h| h.ssh != "local").collect()' \
   '    cfg.into_iter().filter(|h| h.ssh != "local" || h.name == "me").collect()'
# MH5 Windows' local round starts the shell, not the in-process round (red on local_sys_not_kept)
mo '    let got = if windows {' '    let got = if windows && st.slow > 99 {'
# MH6 the sysinfo round is not kept: every round is a first, no CPU (red on second_round_no_cpu)
mo '    if st.sys.is_none() {' '    if st.sys.is_none() || st.slow == 0 {'
# MH7 the local shell is not started (red on local_shell_not_read)
ms '            st.conn = Conn::open(local_cmd());' '            st.conn = Conn::open(local_cmd()).filter(|_| false);'
# MH8 this machine is not the first row (red on rows_wrong)
mp '    let mut out: Vec<Row> = vec![Row {' '    let mut out: Vec<Row> = vec![]; let _ = vec![Row {'
# MH9 this machine's name is not the hosts file's local one (red on rows_wrong)
mp '        .find(|(_, local)| *local)' '        .find(|(_, local)| !*local)'
# MH10 a preview lists the other hosts too (red on preview_rows_others)
mp $'    if preview {\n        return out;\n    }' $'    if preview && out.is_empty() {\n        return out;\n    }'
