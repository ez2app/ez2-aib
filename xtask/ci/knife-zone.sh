#!/usr/bin/env bash
# The zone of this computer itself, for the few knives that cannot bite on UTC (aib-xtask
# knife-groups run --zone-cmd): `knife-zone.sh Asia/Taipei`, and with nothing back to UTC, which
# GitHub's computers are on. TZ alone is not enough: a page test that puts the computer's own zone
# back does not look at it when TZ is set (CK609). GitHub's Linux computers only.
set -euo pipefail
[ "$(uname -s)" = Linux ] || { echo "knife-zone.sh: not a Linux computer"; exit 1; }
[ "${CI:-}" = true ] || { echo "knife-zone.sh: changes the whole computer, so only with CI=true"; exit 1; }
zone=${1:-Etc/UTC}
[ -f "/usr/share/zoneinfo/$zone" ] || { echo "knife-zone.sh: no zone $zone"; exit 1; }
root=(); [ "$(id -u)" = 0 ] || root=(sudo)
"${root[@]}" ln -sfn "/usr/share/zoneinfo/$zone" /etc/localtime
echo "$zone" | "${root[@]}" tee /etc/timezone > /dev/null
[ "$(date +%z)" = "$(TZ=$zone date +%z)" ] || { echo "knife-zone.sh: still on $(date +%z)"; exit 1; }
echo "knife-zone.sh: $zone $(date +%z)"
