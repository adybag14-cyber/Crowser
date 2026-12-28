#!/bin/bash
# Run inside a prepared, private Linux WPT lab. Keep every completed ID.
set -euo pipefail
test -x ./isolate.sh && test -r list.json || { echo "Run from the WPT lab" >&2; exit 2; }
batch() {
    local kind=$1 name=$2 total=$3 step=$4 workers=$5
    local n=0 next limit out="results/$name.jsonl"
    if [[ -f "$out" ]]; then n=$(wc -l < "$out"); fi
    while (( n < total )); do
        limit=$((n + step))
        if (( limit > total )); then limit=$total; fi
        echo "BATCH $n $limit" "$(date -u)" >> "$name.log"
        # --limit selects a cumulative prefix in the runner's deterministic
        # hash order. The runner skips every ID already present in the file.
        if ! nice -n 10 ./isolate.sh chromium "$kind" "$name" "$workers" "$limit" >> "$name.log" 2>&1; then
            next=$(wc -l < "$out")
            if (( next <= n )) || ! tail -n 14 "$name.log" | grep -q "control process stopped"; then
                tail -n 12 "$name.log" >&2
                return 1
            fi
            n=$next
            echo "RESUME $n" "$(date -u)" >> "$name.log"
            continue
        fi
        n=$(wc -l < "$out")
        test "$n" -eq "$limit"
        echo "$name $n/$total"
    done
    test "$n" -eq "$total"
}
batch crashtest fresh030chrome-crash 1682 450 2
batch testharness fresh030chrome-harness 21686 420 4
batch reftest fresh030chrome-ref 27375 245 4
