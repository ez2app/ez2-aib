# Working in this repository

Read [docs/DEV-RULES.md](docs/DEV-RULES.md) before changing anything. In short:

- R1 Rust only; no new Python (`aib-xtask no-new-python`).
- R2 No home-made waiting: Rust timers go through `aibd::timers`; web pages do not poll.
- R3 aibd starts only programs listed in `docs/policy/aibd-spawn-allow.tsv` (run `aib-xtask aibd-spawn`).
- R4–R8 Pull requests only; every required check passes; merge the reviewed commit; authors do not review or merge
  their own change.
- R9–R16 Follow ADR 0001–0009 (`docs/adr/`); credentials never go in a URL; everything runs on macOS and Windows
  and stays Linux-compatible.
- R17–R21 Review, tests and knives, verify by opening it for real, fix at the root, three-line hand-off.
- R22–R23 Four languages for user-facing text; no internal codes on screen.
- R24–R34 Security: only real guards (the person confirms, signatures, another user or machine), fail closed, one
  knife per guard, no keys / hosts / IPs / customer domains in the repo,
  local API on 127.0.0.1 only, untrusted code never as root, personal data stays local, agents never run host
  change scripts.

Cite rule numbers in reviews.
