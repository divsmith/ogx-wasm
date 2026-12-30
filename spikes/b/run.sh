#!/bin/sh
# Spike B: build spike A (interpreter, guest, Unicorn reference), then run the JIT benchmarks.
set -eu
cd "$(dirname "$0")"
mkdir -p results ../a/results
../a/build.sh
python3 -E -P ../a/ref.py ../a/target/guest/guest.bin 500 20000 > ../a/results/reference.json
{ date -u; sysctl -n machdep.cpu.brand_string; uptime; } > results/host.txt
node node-main.mjs
node chrome.mjs
uptime >> results/host.txt
node summary.mjs
