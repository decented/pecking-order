#!/usr/bin/env bash
# Headless smoke test: run a short offscreen benchmark on the software (fallback) adapter and
# check that it exits cleanly, prints its CSV and leaves no crash report. CI runs it on Windows
# (WARP); on Linux it uses llvmpipe/lavapipe when Mesa provides it.
#   tools/benchmark-smoke.sh [GAME_EXECUTABLE] [SECONDS_PER_WINDOW] [standard|classic] [VIEWS]
set -euo pipefail
game=${1:-target/release/pecking-order}
seconds=${2:-10}
profile=${3:-standard}
views=${4:-}
options=()
if [[ -n $views ]]; then
    options+=(--views "$views" --preset medium --warmup 1)
fi
case $profile in
    standard) twists='[1-9][0-9]*' ;;
    classic) twists=0 ;;
    *) echo "benchmark smoke: choose standard or classic" >&2; exit 2 ;;
esac
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
data="$work/data"
mkdir -p "$data"
# Git Bash on Windows: hand the game a Windows path.
if command -v cygpath >/dev/null; then
    export PECK_DATA_DIR=$(cygpath -w "$data")
else
    export PECK_DATA_DIR=$data
fi
status=0
timeout 600 "$game" --benchmark "$seconds" --rules "$profile" --bots 4 --software "${options[@]}" >"$work/out.txt" 2>"$work/err.txt" || status=$?
cat "$work/out.txt"
if [[ -s $work/err.txt ]]; then
    echo "--- stderr" && cat "$work/err.txt"
fi
fail() { echo "benchmark smoke: $*" >&2; exit 1; }
[[ $status == 0 ]] || fail "exit status $status"
grep -Eq "^benchmark profile=$profile rules_version=[0-9]+ twists=$twists edition=(club|council) adapter=.+ window_1_seed=[0-9]+ window_2_seed=[0-9]+ " "$work/out.txt" || fail "missing or incorrect $profile rules metadata"
awk -v views="$views" -f "$(dirname "$0")/benchmark-check.awk" "$work/out.txt" "$work/err.txt" || fail "invalid sample or hitch log"
crashes=$(find "$data" -name 'crash-*.txt')
if [[ -n $crashes ]]; then
    for report in $crashes; do echo "--- $report" && cat "$report"; done
    fail "crash report written"
fi
echo "benchmark smoke: $profile passed (2 windows, no crash report)"
