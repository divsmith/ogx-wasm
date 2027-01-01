#!/bin/sh
# G-GEOM: build the OpenGL reference, compare every scene in Chrome, then time the GPU work.
set -eu
cd "$(dirname "$0")"
for f in glslang.mjs glslang.wasm naga.wasm; do
    [ -f "../c/target/$f" ] || { echo "run spikes/c/run.sh first (missing $f)" >&2; exit 1; }
done
./build-ref.sh
node run.mjs --no-perf
node run.mjs --perf-only --runs 10
