#!/usr/bin/env bash
# aib-knives: os=any
# HZ1–HZ10 (18992 12-15; SPEC-host-plugin-seat-source B, AIB plugin spec v1 r2 §1.1 / §3.2 / §8):
# the AIB 主機 plugin's shell: a page's heartbeat says who looks (a hidden page or one past 45 s is
# nobody, so nothing is sampled); its body reads nothing else; "auto" is decided once from whether
# this computer has another host and the user's switch stays; a plugin folder may not say "auto";
# the stream names hosts by nickname and kind, never a sample's own, and nothing while off.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
H=crates/aibd/src/host_plugin.rs
P=crates/aib-plugin/src/lib.rs
# the test names written out: the knife contract reads only $1..$9
h() { python3 -I scripts/knife.py crates/aibd/src/host_plugin.rs "$1" "$2" \
  --expect-fail host_plugin::tests::the_host_plugin_samples_only_while_a_page_looks_and_lists_hosts_by_name \
  -- cargo test -p aibd --locked --lib host_plugin::tests::the_host_plugin_samples_only_while_a_page_looks_and_lists_hosts_by_name; }
# HZ1 a hidden page counts as looking (reason: hidden_page_looked)
h '        if of == id && v.visible {' '        if of == id && (v.visible || true) {'
# HZ2 a heartbeat past 45 s kept (reason: stale_watch_kept)
h '    w.retain(|_, v| now.saturating_duration_since(v.at) < WATCH_TTL);' '    w.retain(|_, v| now.saturating_duration_since(v.at) < WATCH_TTL * 2);'
# HZ3 "auto" on with no other host (reason: auto_on_without_hosts)
h '    lease_others + managed > 0' '    lease_others + managed > 0 || true'
# HZ4 "auto" decided again over the user's switch (reason: auto_decided_again)
h '    if set.contains_key(PLUGIN) {' '    if set.contains_key(PLUGIN) && false {'
# HZ5 the hosts file's own local machine listed (reason: rows_wrong)
h '        if !local && !out.iter().any(|r| r.name == *name) {' '        if (!local || true) && !out.iter().any(|r| r.name == *name) {'
# HZ6 a sample names its host (reason: sample_named_host)
h '                    if k != "name" && k != "kind" {' '                    if k != "kind" {'
# HZ7 the stream lists hosts while the plugin is off (reason: off_plugin_said_hosts)
h '    if !on {' '    if !on && false {'
# HZ8 a focus name past the most read (reason: bad_watch_read)
h 'f.chars().count() <= NAME_MAX' 'f.chars().count() <= NAME_MAX + 1'
# HZ9 the heartbeat's body reads another key (reason: bad_watch_read)
h '"type" | "id" | "visible" | "focus"' '"type" | "id" | "visible" | "focus" | "host"'
# HZ10 a plugin folder says "auto" (reason: folder_auto_read)
python3 -I scripts/knife.py crates/aib-plugin/src/lib.rs '        Some("auto") if builtin => (false, true),' '        Some("auto") => (false, builtin || true),' \
  --expect-fail plugins_page::tests::every_builtin_plugin_reads \
  -- cargo test -p aibd --locked --lib plugins_page::tests::every_builtin_plugin_reads
echo "knives-host-plugin: 全咬"
