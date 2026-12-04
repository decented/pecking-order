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
# SOAK_SEATS picks the room sizes (default "8 16"; the 32-rider target is
# "8 16 32"). SOAK_TWISTS runs every case under the experimental rules as
# well, e.g. "1 15" for Nobody dies and for all four switches; logs carry a
# -t<bits> suffix.
seat_list=${SOAK_SEATS:-8 16}
twist_list=${SOAK_TWISTS:-}
run_case() {
    local seats=$1 profile=$2 twists=${3:-0}
    local log="$report_dir/$1-$2.log"
    if [ "$twists" != 0 ]; then log="$report_dir/$1-$2-t$twists.log"; fi
    local available
    available=$(df -PB1 . | awk 'END {print $4}')
    if [ "$available" -lt 6000000000 ]; then echo "Storage below 6 GB"; return 1; fi
    SOAK_TWISTS=$twists "$bin" "$seats" "$profile" 600 "$record_dir/$seats-$profile-t$twists" > "$log" 2>&1
}
for seats in $seat_list; do
  for twists in 0 $twist_list; do
    ids=()
    failed=0
    for profile in clean rtt50 rtt100 loss jitter cap; do
        run_case "$seats" "$profile" "$twists" &
        ids+=("$!")
        if (( ${#ids[@]} == jobs )); then
            for id in "${ids[@]}"; do wait "$id" || failed=1; done
            ids=()
        fi
    done
    for id in "${ids[@]}"; do wait "$id" || failed=1; done
    if (( failed )); then exit 1; fi
  done
done
