#!/usr/bin/env bash
# Build all nxdk samples and boot each once in xemu, capturing screenshots.
#
#   tools/oracles/run_nxdk.sh [sample ...]
#
# Environment: NXDK_DIR (default ../xbox-emu-ref/nxdk), XEMU_BIN (default the
# patched build; screenshots need patch 0002), SECONDS_PER_DEMO (default 30).
# Needs brew llvm, lld, bison, flex, cmake.
# Output: reference/nxdk/<sample>/*.png and artifacts/xemu/nxdk/<sample>/.
set -euo pipefail

repo="$(cd "$(dirname "$0")/../.." && pwd)"
export NXDK_DIR="${NXDK_DIR:-$(cd "$repo/../xbox-emu-ref/nxdk" && pwd)}"
xemu="${XEMU_BIN:-$repo/../xbox-emu-ref/xemu-build/dist/xemu.app/Contents/MacOS/xemu}"
for f in llvm lld bison flex; do PATH="$(brew --prefix "$f")/bin:$PATH"; done
export PATH="$NXDK_DIR/bin:$PATH"

[ $# -gt 0 ] || set -- $(ls "$NXDK_DIR/samples")
mkdir -p "$repo/artifacts/xemu/nxdk"
for n in "$@"; do
    dir="$NXDK_DIR/samples/$n"
    if ! make -C "$dir" NXDK_DIR="$NXDK_DIR" -j6 >"$repo/artifacts/xemu/nxdk/$n-build.txt" 2>&1; then
        echo "$n: BUILD FAILED"
        continue
    fi
    iso="$(ls "$dir"/*.iso | head -1)"
    XEMU_SHOT_INTERVAL=5 python3 "$repo/tools/oracles/run_xemu.py" --xemu "$xemu" \
        --run-dir "$repo/artifacts/xemu/nxdk/$n" --shots-dir "$repo/reference/nxdk/$n" \
        --dvd "$iso" --at "${SECONDS_PER_DEMO:-30}" >"$repo/artifacts/xemu/nxdk/$n-run.txt" 2>&1 ||
        { echo "$n: RUN FAILED"; continue; }
    echo "$n: built, ran, $(ls "$repo/reference/nxdk/$n" | wc -l | tr -d ' ') screenshots, $(shasum -a 256 "$dir/bin/default.xbe" | cut -c1-16)"
done
