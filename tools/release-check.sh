#!/usr/bin/env bash
# Refuse to publish a release until CI has passed on the commit it ships.
#
#   tools/release-check.sh [COMMIT]
#
# COMMIT defaults to origin/main. Every job of the CI workflow on that commit
# must have finished with success, the balance job ("Standard balance and Ride
# ramp") included, and its output is saved as dist/balance-COMMIT.txt to
# attach to the release. Run it after pushing and before `gh release create` and
# tools/publish-apt.sh; it waits while the run is still going.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
git -C "$root" fetch -q origin main
commit=$(git -C "$root" rev-parse "${1:-origin/main}")
balance="Standard balance and Ride ramp"

while :; do
    run=$(gh run list --commit "$commit" --workflow CI --limit 1 \
        --json databaseId,status,conclusion \
        -q '.[0] | "\(.databaseId) \(.status) \(.conclusion)"')
    if [[ -z $run ]]; then
        echo "No CI run for $commit yet: push it first, or wait for it to start" >&2
        sleep 20
        continue
    fi
    read -r id status conclusion <<<"$run"
    if [[ $status != completed ]]; then
        echo "CI run $id on ${commit:0:7} is $status; waiting"
        sleep 60
        continue
    fi
    break
done

jobs=$(gh run view "$id" --json jobs -q '.jobs[] | "\(.conclusion)\t\(.name)"')
echo "$jobs"
grep -q "^success	$balance\$" <<<"$jobs" || {
    echo "The balance job did not pass on ${commit:0:7}: do not publish" >&2
    exit 1
}
if grep -qv '^success	' <<<"$jobs" || [[ $conclusion != success ]]; then
    echo "CI run $id did not pass on ${commit:0:7}: do not publish" >&2
    exit 1
fi
# Keep the balance probes' output beside the packages, to attach to the release.
job=$(gh run view "$id" --json jobs -q ".jobs[] | select(.name == \"$balance\") | .databaseId")
mkdir -p "$root/dist"
gh run view --job "$job" --log \
    | awk -F'\t' '$2 ~ /^Check / { sub(/^[^ ]* /, "", $3); print $3 }' \
    | grep -v $'\e' | grep -vE '^[[:space:]]|##\[|^(shell|env):' > "$root/dist/balance-${commit:0:7}.txt" || true
echo "balance probe output: dist/balance-${commit:0:7}.txt"
echo "CI passed on ${commit:0:7}, balance job included: clear to publish"
