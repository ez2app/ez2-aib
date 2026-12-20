#!/usr/bin/env bash
# aib-knives: os=any
# HS1–HS6 (18992 12-16; 9ad07 r41 ledger #8, afb95 REVIEW-r41-plans #8): a preview connects to no
# host: its sampler reads this machine only and with no ssh, its host list is empty, a host plan
# is refused; it never falls back to this user's ssh keys. Run from the repo root; -eo pipefail like `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
hs() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail host_sampler::tests::a_preview_connects_to_no_host \
  -- cargo test -p aibd --locked --lib host_sampler::tests::a_preview_connects_to_no_host; }
# HS1 a preview's host list is the hosts file's (red on preview_samples_hosts)
hs crates/aibd/src/host_sampler.rs $'    if preview {\n        return Vec::new();' \
   $'    if preview && cfg.is_empty() {\n        return Vec::new();'
# HS2 (retired 12-18: a preview starts the sampler for this machine only, read with no ssh;
#     the preview's host list is guarded by HS1 / HS3, this machine by knives-host-local MH1–MH10)
# HS2b the preview's sampler reads this machine over ssh (red on local_round_uses_ssh)
hs crates/aibd/src/host_sampler.rs '            st.conn = Conn::open(local_cmd());' \
   '            st.conn = Conn::open(local_cmd()).or_else(|| { let _ = "ssh"; None });'
# HS3 the sampler's list is not asked as a preview's (red on preview_samples_hosts)
hs crates/aibd/src/host_sampler.rs '        hosts_for(crate::preview::is_preview(), cfg),' \
   '        hosts_for(crate::preview::is_preview() && cfg.is_empty(), cfg),'
# HS4 a preview plans a host clean over ssh (red on preview_plans_hosts)
hs crates/aibd/src/host_clean.rs $'    if crate::preview::is_preview() {\n        return Err("preview_no_hosts");' \
   $'    if crate::preview::is_preview() && name.is_empty() {\n        return Err("preview_no_hosts");'
# HS5 (afb95 REVIEW-r41-code N4) a preview pushes a branch with this user's ssh keys (red on preview_pushes repo_push)
hs crates/aibd/src/repo_push.rs $'    if crate::preview::is_preview() {\n        return refuse(&no(StatusCode::FORBIDDEN, "preview_no_push"));' \
   $'    if crate::preview::is_preview() && by.is_empty() {\n        return refuse(&no(StatusCode::FORBIDDEN, "preview_no_push"));'
# HS6 (N4) a preview opens a pull request with this user's token (red on preview_pushes pr_open)
hs crates/aibd/src/pr_open.rs $'    if crate::preview::is_preview() {\n        return refuse(&no(StatusCode::FORBIDDEN, "preview_no_push"));' \
   $'    if crate::preview::is_preview() && by.is_empty() {\n        return refuse(&no(StatusCode::FORBIDDEN, "preview_no_push"));'
