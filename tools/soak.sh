#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
report_dir=${SOAK_REPORT_DIR:-reports/network}
record_dir=${SOAK_RECORD_DIR:-target/soak-records}
mkdir -p "$report_dir"
profile=${SOAK_BUILD_PROFILE:-dev}
case "$profile" in dev) bin=target/debug/examples/soak ;; release) bin=target/release/examples/soak ;; *) exit 2 ;; esac
cargo build --locked --profile "$profile" -j3 -p peck-session --example soak
sha256sum "$bin" > "$report_dir/binary.sha256"
jobs=${SOAK_JOBS:-1}
case "$jobs" in 1|2|3|6) ;; *) echo "Use one, two three or six simultaneous rooms"; exit 2;; esac
run_case() {
    local seats=$1 profile=$2 log="$report_dir/$1-$2.log"
    local available
    available=$(df -PB1 . | awk 'END {print $4}')
    if [ "$available" -lt 6000000000 ]; then echo "Storage below 6 GB"; return 1; fi
    "$bin" "$seats" "$profile" 600 "$record_dir/$seats-$profile" > "$log" 2>&1
}
for seats in 8 16; do
    ids=()
    failed=0
    for profile in clean rtt50 rtt100 loss jitter cap; do
        run_case "$seats" "$profile" &
        ids+=("$!")
        if (( ${#ids[@]} == jobs )); then
            for id in "${ids[@]}"; do wait "$id" || failed=1; done
            ids=()
        fi
    done
    for id in "${ids[@]}"; do wait "$id" || failed=1; done
    if (( failed )); then exit 1; fi
done
