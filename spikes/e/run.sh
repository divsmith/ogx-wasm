#!/bin/bash
# Spike E: disc streaming via File.slice() in a worker. Non-interactive.
# Env overrides: XISO, CHROME, TRIALS.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# Disc clones and the browser profile live outside the repo and are removed on exit.
tmp="$(mktemp -d "${TMPDIR:-/tmp}/spike-e.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$here/results"
node "$here/run.mjs" "$tmp" 2>&1 | tee "$here/results/summary.txt"
