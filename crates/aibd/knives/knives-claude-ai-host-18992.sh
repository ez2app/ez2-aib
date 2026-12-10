#!/usr/bin/env bash
# aib-knives: os=any
# CA1–CA2 (18992 12-09; 5b560: claude 2.1.340 `auth login --claudeai` prints https://claude.ai/oauth/…
# first, Andy 11:09 重綁 Claude ended url_host_refused): claude's sign-in address may be on claude.ai
# as well as claude.com, each host exactly, for claude only. Each, broken, turns the test red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ca() { python3 -I scripts/knife.py crates/aibd/src/provider_login.rs "$1" "$2" \
  --expect-fail provider_login::tests::only_the_providers_own_sign_in_address_is_handed_on \
  -- cargo test -p aibd --locked --lib provider_login::tests::only_the_providers_own_sign_in_address_is_handed_on; }
# CA1 claude.ai is refused again (reason: claude_ai_refused)
ca '    let want = other_host(provider, &rest[..cut]).unwrap_or(want);' '    let want = other_host(provider, &rest[..cut]).and(None::<&str>).unwrap_or(want);'
# CA2 another provider's round takes claude.ai (reason: other_provider_host)
ca '        .find(|(p, h)| *p == provider && *h == host)' '        .find(|(p, h)| (*p == provider || !p.is_empty()) && *h == host)'
echo "knives-claude-ai-host: 全咬"
