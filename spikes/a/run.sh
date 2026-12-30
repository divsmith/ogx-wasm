#!/bin/sh
# Spike A: build, create the Unicorn reference, run Node and headless Chrome, summarize.
set -eu
cd "$(dirname "$0")"
mkdir -p results
./build.sh
# -E -P (not -I): unicorn is installed in the user site-packages.
python3 -E -P ref.py target/guest/guest.bin 500 20000 > results/reference.json
{ date -u; sysctl -n machdep.cpu.brand_string; uptime; } > results/host.txt
node node-main.mjs
node chrome.mjs
uptime >> results/host.txt
node summary.mjs
