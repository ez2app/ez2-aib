#!/usr/bin/env bash
# aib-knives: os=unix
# HV1–HV18 (18992 12-15; AIB plugin spec v1 r3 §5 / §8; HV10–14 afb95 M1–M3): the AIB 主機 sampler. One long-lived
# connection answers round after round and ends each answer with @@end; one that hangs is cut at
# the limit; the remote command is the fixed loop, never a hosts-file word; a macOS and a Linux
# round read into the same fields (Linux CPU is busy ticks between rounds, iowait idle); free space
# under 25 GB is low; the open panel's host is sampled every 10 s, one that did not answer 120 s;
# the stream says how old each sample is. os=unix: the connection test runs /bin/sh.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
S=crates/aibd/src/host_sampler.rs
# the test names written out: the knife contract reads only $1..$9
r() { python3 -I scripts/knife.py crates/aibd/src/host_sampler.rs "$1" "$2" \
  --expect-fail host_sampler::tests::a_host_round_reads_cpu_memory_space_and_heat_on_macos_and_linux \
  -- cargo test -p aibd --locked --lib host_sampler::tests::a_host_round_reads_cpu_memory_space_and_heat_on_macos_and_linux; }
c() { python3 -I scripts/knife.py crates/aibd/src/host_sampler.rs "$1" "$2" \
  --expect-fail host_sampler::tests::a_host_connection_answers_each_round_and_one_that_hangs_is_cut \
  -- cargo test -p aibd --locked --lib host_sampler::tests::a_host_connection_answers_each_round_and_one_that_hangs_is_cut; }
# HV1 the remote loop never ends its answer (reason: first_round)
c ' 2>/dev/null; echo @@end;; *) exit 0;;' ' 2>/dev/null; echo @@nd;; *) exit 0;;'
# HV2 a round that hangs is not said to have no answer (reason: hang_not_cut)
c '                return Err(NO_ANSWER);' '                return Err(if NO_ANSWER.is_empty() { NO_ANSWER } else { GONE });'
# HV3 the remote command carries a hosts-file word (reason: remote_not_constant)
c '        *last = REMOTE_LOOP.to_owned();' '        *last = format!("{REMOTE_LOOP}; : {}", h.name);'
# HV4 iowait counted busy (reason: linux_cpu)
r '                    let idle = n[3] + n[4];' '                    let idle = n[3] + n[4] * 0;'
# HV5 macOS memory read as free pages, not bytes (reason: mac_mem)
r '        (Some(all), Some(page), Some(free), _, _) => Some((all, all - free * page)),' '        (Some(all), Some(page), Some(free), _, _) => Some((all, all - free + page * 0.0)),'
# HV6 low space never said (reason: low_not_said)
r '                    f.insert("low".into(), json!(free_gb < low_free_gb as f64));' '                    f.insert("low".into(), json!(free_gb < low_free_gb as f64 * 0.0));'
# HV7 the open panel's host not sampled faster
r '    } else if focus.contains(name) {' '    } else if focus.contains(name) && false {'
# HV8 a machine that did not answer is asked at the usual cadence (reason: offline_fast)
r '    if !answered {' '    if !answered && false {'
# HV9 a sample's age not said
r '            v["age_s"] = json!((now_epoch - e).max(0.0).round() as u64);' '            v["age_s"] = json!((now_epoch * 0.0 + e).max(0.0).round() as u64);'
# HV10–HV14 (afb95 REVIEW-host-sampler-96bfbdb729 M1–M3, N3): the forced ssh options and ssh -G
g() { python3 -I scripts/knife.py crates/aibd/src/host_sampler.rs "$1" "$2" \
  --expect-fail host_sampler::tests::a_host_connection_is_opened_only_when_ssh_g_shows_the_forced_values \
  -- cargo test -p aibd --locked --lib host_sampler::tests::a_host_connection_is_opened_only_when_ssh_g_shows_the_forced_values; }
# HV10 ControlMaster=no not given (reason: not_forced)
c '        .flat_map(|f| ["-o".to_owned(), (*f).to_owned()]);' '        .skip(1).flat_map(|f| ["-o".to_owned(), (*f).to_owned()]);'
# HV11 the forced options put after `--`, as the remote command's words (reason: not_forced)
c '    a.splice(at..at, forced);' '    a.splice(at + 1..at + 1, forced);'
# HV12 a config's ControlMaster auto taken (reason: master_taken)
g '    let forced = is("controlmaster", &["no", "false"])' '    let forced = is("controlmaster", &["no", "false", "auto"])'
# HV13 a config's accept-new taken (reason: accept_new_taken)
g '        && is("stricthostkeychecking", &["true", "yes"])' '        && is("stricthostkeychecking", &["true", "yes", "accept-new"])'
# HV14 a ProxyCommand taken (reason: proxy_command_taken)
g '    if !unset("proxycommand") {' '    if !unset("proxycommand") && false {'
# HV15 (afb95 dfec798762 N9) an unknown host key said as a plain end (reason: host_key_not_said)
c '    if text.contains("Host key verification failed") {' '    if text.contains("Host key verification failed") && false {'
# HV16 (9ad07 R33) the owner's id_rsa offered (reason: owner_key_taken)
g '    if owner_key {' '    if owner_key && false {'
# HV17 (9ad07 R33) the account's default keys offered (reason: default_keys_taken)
g '        && is("identitiesonly", &["yes", "true"])' '        && is("identitiesonly", &["yes", "true", "no"])'
# HV18 (9ad07 12-15 q_ff226) the local agent forwarded (reason: agent_forward_taken)
g '        && is("forwardagent", &["no", "false"])' '        && is("forwardagent", &["no", "false", "yes"])'
