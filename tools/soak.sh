#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -v SOAK_ARENA ]]; then
    echo "SOAK_ARENA is obsolete. Standard rooms use Arena FPS for every mounted rider." >&2
    unset SOAK_ARENA
fi
report_dir=${SOAK_REPORT_DIR:-reports/network}
record_dir=${SOAK_RECORD_DIR:-target/soak-records}
mkdir -p "$report_dir"
mkdir -p "$record_dir"
bin=${SOAK_BIN:-}
if [[ -z $bin ]]; then
    build_profile=${SOAK_BUILD_PROFILE:-dev}
    case $build_profile in
        dev) bin=target/debug/examples/soak ;;
        release) bin=target/release/examples/soak ;;
        *) echo "Choose dev or release for SOAK_BUILD_PROFILE" >&2; exit 2 ;;
    esac
    cargo build --locked --profile "$build_profile" -j3 -p peck-session --example soak
fi
# A workspace build can replace target/release/examples/soak while the
# matrix is between cases. Pin the executable for this run before hashing it.
runner=$(mktemp -d "$report_dir/runner.XXXXXX")
cp -- "$bin" "$runner/soak"
bin="$runner/soak"
sha256sum "$bin" > "$report_dir/binary.sha256"
jobs=${SOAK_JOBS:-1}
case "$jobs" in 1|2|3|6) ;; *) echo "Use one, two, three or six simultaneous rooms" >&2; exit 2;; esac
# Defaults run the full standard matrix with one room at a time. Use SOAK_RULES
# for named profiles, or SOAK_TWISTS to add experimental bit sets to the matrix.
read -r -a seat_list <<< "${SOAK_SEATS:-8 16}"
read -r -a links <<< "${SOAK_LINKS:-clean rtt50 rtt100 loss jitter cap}"
read -r -a profiles <<< "${SOAK_RULES:-standard}"
read -r -a twist_list <<< "${SOAK_TWISTS:-}"
seconds=${SOAK_SECONDS:-600}
if (( ${#seat_list[@]} == 0 || ${#links[@]} == 0 || ${#profiles[@]} == 0 )); then
    echo "Specify at least one seat count, link and rules profile" >&2
    exit 2
fi
run_case() {
    local seats=$1 link=$2 profile=$3
    local log="$report_dir/$seats-$link-$profile.log"
    local available records status=0
    available=$(df -PB1 "$record_dir" | awk 'END {print $4}')
    if [ "$available" -lt 6000000000 ]; then echo "Storage below 6 GB" >&2; return 1; fi
    records=$(mktemp -d "$record_dir/$seats-$link-$profile.XXXXXX")
    case $profile in
        standard|classic)
            "$bin" "$seats" "$link" "$seconds" "$records" --rules "$profile" > "$log" 2>&1 || status=$?
            ;;
        t*)
            SOAK_TWISTS=${profile#t} "$bin" "$seats" "$link" "$seconds" "$records" > "$log" 2>&1 || status=$?
            ;;
    esac
    printf '%s (exit %s, recordings in %s)\n' "$log" "$status" "$records"
    cat "$log"
    return "$status"
}
for profile in "${profiles[@]}"; do
    case $profile in standard|classic) ;; *) echo "Unknown SOAK_RULES profile $profile" >&2; exit 2 ;; esac
done
for bits in "${twist_list[@]}"; do
    [[ $bits =~ ^[0-9]+$ ]] || { echo "Invalid SOAK_TWISTS bits $bits" >&2; exit 2; }
    profiles+=("t$bits")
done
failed=0
for seats in "${seat_list[@]}"; do
  for profile in "${profiles[@]}"; do
    ids=()
    for link in "${links[@]}"; do
        run_case "$seats" "$link" "$profile" &
        ids+=("$!")
        if (( ${#ids[@]} == jobs )); then
            for id in "${ids[@]}"; do wait "$id" || failed=1; done
            ids=()
        fi
    done
    for id in "${ids[@]}"; do wait "$id" || failed=1; done
  done
done
exit "$failed"
