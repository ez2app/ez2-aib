#!/usr/bin/env bash
# One walk of the 先不做 steps for crates/aib-accept/knives/knives-by-hand-devflow-walk.sh, which calls this
# once a knife: devflow-walk-once.sh NAME, with WALK_BROWSER and WALK_OUT as that file says. The receipt is
# $WALK_OUT/NAME.txt. scripts/knife.py reads `test <name> ... FAILED`: a red step is said that way, its name
# in one word. A walk that did not come to its end, or a build that did not, names no step and is no bite.
set -eu
umask 022
: "${WALK_BROWSER:?the browser to walk in}"
: "${WALK_OUT:?the folder for the receipts}"
out="$WALK_OUT/${1:?the name of the receipt}"
cargo build -q -p aibd -p aib-accept --locked --bin aibd --bin aib-accept-devflow
to="${CARGO_TARGET_DIR:-target}/debug"
rc=0
"$to/aib-accept-devflow" --aibd "$to/aibd" --browser "$WALK_BROWSER" --shots "$out-shots" > "$out.txt" 2>&1 || rc=$?
cat "$out.txt"
sed -n 's/^STEP \(.*\) FAIL :: .*/\1/p' "$out.txt" | while IFS= read -r s; do
  echo "test walk::$(printf %s "$s" | tr ' ' '_') ... FAILED"
done
exit "$rc"
