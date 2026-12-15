#!/usr/bin/env bash
# Offscreen runs only. Example quick check on Linux without a GPU:
# BENCH_SOFTWARE=1 BENCH_SECONDS=1 BENCH_WARMUP=1 BENCH_ARENAS=coop \
# BENCH_BOTS=8 BENCH_PRESETS=low BENCH_VIEWS="1 4" bash tools/benchmark-matrix.sh
set -euo pipefail
game=${1:-target/release/pecking-order}
report=${2:-reports/benchmark-$(date -u +%Y%m%dT%H%M%SZ)}
profile=${BENCH_RULES:-standard}
seconds=${BENCH_SECONDS:-600}
warmup=${BENCH_WARMUP:-30}
resolution=${BENCH_RESOLUTION:-1080p}
software=${BENCH_SOFTWARE:-0}
read -r -a arenas <<< "${BENCH_ARENAS:-coop-oval glacier flyover mesa}"
read -r -a presets <<< "${BENCH_PRESETS:-medium}"
read -r -a seats <<< "${BENCH_BOTS:-8 16}"
read -r -a views <<< "${BENCH_VIEWS:-1 2 3 4}"

fail() { echo "benchmark matrix: $*" >&2; exit 1; }
[[ -x $game ]] || fail "build the game or pass its executable as the first argument"
[[ $profile == standard || $profile == classic ]] || fail "unknown rules"
[[ $seconds =~ ^[1-9][0-9]{0,2}$ && $seconds -le 600 ]] || fail "BENCH_SECONDS must be 1 to 600"
[[ $warmup =~ ^(0|[1-9][0-9]{0,2})$ && $warmup -le 600 ]] || fail "BENCH_WARMUP must be 0 to 600"
options=()
case $resolution in
    1080p) options+=(--1080p) ;;
    720p) ;;
    *) fail "choose 720p or 1080p" ;;
esac
case $software in
    1) options+=(--software) ;;
    0) ;;
    *) fail "BENCH_SOFTWARE must be 1 or 0" ;;
esac
count=$((${#arenas[@]} * ${#seats[@]} * ${#presets[@]} * ${#views[@]}))
((count)) || fail "empty selection"
for arena in "${arenas[@]}"; do
    [[ $arena =~ ^(coop|coop-xl|red-gorge|thornwatch|clover|serpent|quarry|polder|cinder|coop-oval|glacier|flyover|mesa)$ ]] || fail "unknown arena $arena"
done
for preset in "${presets[@]}"; do
    [[ $preset =~ ^(ultra-low|low|medium|high|ultra)$ ]] || fail "unknown preset $preset"
done
for bots in "${seats[@]}"; do
    [[ $bots =~ ^([1-9]|1[0-6])$ ]] || fail "choose 1 to 16 bots"
    for n in "${views[@]}"; do
        [[ $n =~ ^[1-4]$ && $n -le $bots ]] || fail "choose 1 to 4 views with a bot for each"
    done
done

mkdir -p -- "$(dirname -- "$report")"
mkdir -- "$report" || fail "choose a new report directory"
mkdir -- "$report/data"
export PECK_DATA_DIR="$report/data"
if command -v cygpath >/dev/null; then
    PECK_DATA_DIR=$(cygpath -w "$PECK_DATA_DIR")
fi
"$game" --version > "$report/version.txt"
sha256sum "$game" >> "$report/version.txt"
echo "$count cases, at least $((count * (warmup + 2 * seconds))) s. Report in $report."
index=0
run_case() {
    local key="$arena-$bots-$preset-$n"
    local output="$report/$key.txt" errors="$report/$key.log"
    [[ ! -e $output ]] || fail "duplicate case $key"
    index=$((index + 1))
    echo "[$index/$count] $key"
    "$game" --benchmark "$seconds" --rules "$profile" --arena "$arena" \
        --bots "$bots" --preset "$preset" --views "$n" --warmup "$warmup" \
        "${options[@]}" > "$output" 2> "$errors" || fail "$key failed, see $errors"
    awk -v views="$n" -f "$(dirname "$0")/benchmark-check.awk" "$output" "$errors" || fail "$key"
    grep -q "^benchmark profile=$profile .* preset=$preset warmup_s=$warmup .* bots=$bots" "$output" || fail "unexpected settings for $key"
    awk -v meta="$profile,$resolution,$arena,$bots,$preset,$warmup,$seconds" -v first="$index" '
        { sub(/\r$/, "") }
        /^window,frames,/ && first == 1 {print "profile,resolution,arena,bots,preset,warmup_s,seconds," $0}
        /^[12],/ {print meta "," $0}
    ' "$output" >> "$report/windows.csv"
}
for arena in "${arenas[@]}"; do
    for bots in "${seats[@]}"; do
        for preset in "${presets[@]}"; do
            for n in "${views[@]}"; do
                run_case
            done
        done
    done
done
[[ -z $(find "$report/data" -name 'crash-*.txt' -print -quit) ]] || fail "crash report in $report/data"
echo "Checked $((2 * count)) windows. See $report/windows.csv and per-case logs for hitches."
