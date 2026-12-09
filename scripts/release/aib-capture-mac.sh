#!/usr/bin/env bash
# aib-capture for one signed aibd (afb95 DESIGN-screen-perm-seat-inherit-fix r0, SI5 / SI6), macOS.
#   scripts/release/aib-capture-mac.sh <signed aibd> <out file>
# Run from the repo root. Steps, each stops the script on failure (exit 3–9):
#   1. the aibd is signed with the hardened runtime (flags include 0x10000) and has no entitlement;
#   2. its CDHash is read and built into aib-capture (AIB_CAPTURE_PARENT_CDHASH; aib-capture asks
#      the system or runs the crosshair only for a parent with exactly that CDHash);
#   3. aib-capture is signed: ad hoc, hardened runtime, identifier app.Ez2.AIB.capture, no entitlement;
#   4. read back: `aib-capture expect` prints the same CDHash, its flags include 0x10000, no
#      entitlement. Prints `aib-capture <sha256> for aibd <cdhash>` last.
# The swap sheet puts both files in place together and reads step 4 back again on the installed pair.
set -euo pipefail
[ "$#" -eq 2 ] || { echo "usage: $0 <signed aibd> <out file>" >&2; exit 2; }
AIBD="$1"
OUT="$2"
CS=/usr/bin/codesign
[ -f "$AIBD" ] && [ ! -L "$AIBD" ] || { echo "not a plain file: $AIBD" >&2; exit 3; }
[ ! -e "$OUT" ] || { echo "already there (not overwritten): $OUT" >&2; exit 3; }

info() { "$CS" -dvvv "$1" 2>&1; }
cdhash_of() { info "$1" | /usr/bin/sed -n 's/^CDHash=\([0-9a-f]\{40\}\)$/\1/p'; }
runtime_on() { info "$1" | /usr/bin/grep -E '^CodeDirectory .* flags=0x[0-9a-f]*\(.*runtime.*\)' >/dev/null; }
no_entitlements() {
  local e
  e=$("$CS" -d --entitlements - "$1" 2>/dev/null) || return 1
  [ -z "$e" ]
}

# 1
runtime_on "$AIBD" || { echo "aibd is not signed with the hardened runtime" >&2; exit 4; }
no_entitlements "$AIBD" || { echo "aibd has entitlements (or they cannot be read)" >&2; exit 4; }
CD=$(cdhash_of "$AIBD")
[ "${#CD}" -eq 40 ] || { echo "aibd CDHash not read" >&2; exit 5; }

# 2
# AIB_CAPTURE_TARGET (optional, e.g. aarch64-apple-darwin): built for that target, as the release
# workflow builds aibd; without it, for this Mac
if [ -n "${AIB_CAPTURE_TARGET:-}" ]; then
  AIB_CAPTURE_PARENT_CDHASH="$CD" cargo build --release --locked -p aib-capture --target "$AIB_CAPTURE_TARGET"
  BUILT="${CARGO_TARGET_DIR:-target}/$AIB_CAPTURE_TARGET/release/aib-capture"
else
  AIB_CAPTURE_PARENT_CDHASH="$CD" cargo build --release --locked -p aib-capture
  BUILT="${CARGO_TARGET_DIR:-target}/release/aib-capture"
fi
[ -f "$BUILT" ] || { echo "no $BUILT" >&2; exit 6; }
/bin/cp "$BUILT" "$OUT"

# 3
"$CS" -s - -f --options runtime --identifier app.Ez2.AIB.capture "$OUT"

# 4
GOT=$("$OUT" expect) || { echo "aib-capture expect failed" >&2; exit 7; }
[ "$GOT" = "$CD" ] || { echo "aib-capture is built for $GOT, not $CD" >&2; exit 7; }
runtime_on "$OUT" || { echo "aib-capture is not signed with the hardened runtime" >&2; exit 8; }
no_entitlements "$OUT" || { echo "aib-capture has entitlements (or they cannot be read)" >&2; exit 8; }
"$CS" -v --strict "$OUT" || { echo "aib-capture signature does not verify" >&2; exit 9; }
SHA=$(/usr/bin/shasum -a 256 "$OUT" | /usr/bin/cut -c1-64)
echo "aib-capture $SHA for aibd $CD"
