#!/bin/bash
# Usage: run_probe.sh SHARED_DIR MODE...   with HOSTS="ssh commands, one per line" for the other machines.
# Runs nfs_probe.py on this and the other machines at the same moment, then sums the counters.
# Creates and removes its own SHARED_DIR/probe.*; each mode is cut off after 45 s.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
d="$(mktemp -d "$1/probe.XXXXXX")"; shift
chmod 2770 "$d"; trap 'rm -rf "$d"' EXIT
cp "$here/nfs_probe.py" "$d/p.py"; chmod 660 "$d/p.py"
for mode in "$@"; do
    data="$d/$mode"; mkdir "$data"; chmod 2770 "$data"
    for i in 0 1 2 3 4 5 6 7 8 9 a b c d e f; do mkdir "$data/$i"; chmod 2770 "$data/$i"; done
    for i in $(seq 0 15); do echo 0 >"$data/counter$i"; chmod 660 "$data/counter$i"; done
    start=$(($(date +%s) + 4))
    cmd="umask 007; timeout 45 python3 -I $d/p.py $mode $data $start || echo '$mode cut off or failed'"
    while IFS= read -r host; do [ -z "$host" ] || $host "$cmd" </dev/null & done <<<"${HOSTS:-}"
    bash -c "$cmd" & wait
    sleep 1; case $mode in *lock*) echo "$mode counters sum to $(awk '{s += $1} END {print s}' "$data"/counter*)";; esac
done
