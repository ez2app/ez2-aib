# WIP: work in progress, not for merging

This branch has no PR and is not meant to be merged. It keeps work in progress so the next session can pick it up.

## aib-login-ticket-fips204-0.5.2.patch
- What: the test-only dev-dependency fips204 goes from 0.5.1 to 0.5.2 (RUSTSEC-2026-0707). Only `crates/aib-login-ticket/Cargo.toml` and `Cargo.lock` change.
- Applies to: branch `claude/fips204-0.5.1` (draft PR #1037), on top of 49c7945feb2e0165c441282e52b16d5061f0c3ba.
- Kept here as a file, not pushed to #1037: pushing a change to Cargo.lock or aib-login-ticket starts the cloud-host workflow, and #1037 waits until the current GitHub round on preview.27 has ended.
- Apply: `git checkout claude/fips204-0.5.1 && git am docs/wip-bot-1223/aib-login-ticket-fips204-0.5.2.patch`
- Tested (Linux, cloud, empty HOME): `cargo test -p aib-login-ticket`: 32 passed. cargo-audit 0.23.0 with the ignores listed in `.github/cargo-audit-ignore.txt`: no vulnerabilities.
- Not tested: macOS, Windows.
