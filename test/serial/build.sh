#!/usr/bin/env bash
# Build the serial test disc into artifacts/serial/ (gitignored).
#
#   test/serial/build.sh
#
# Environment: NXDK_DIR (default ../xbox-emu-ref/nxdk, already built by
# tools/oracles/run_nxdk.sh). Needs brew llvm, lld, bison, flex, cmake.
set -euo pipefail
repo="$(cd "$(dirname "$0")/../.." && pwd)"
export NXDK_DIR="${NXDK_DIR:-$(cd "$repo/../xbox-emu-ref/nxdk" && pwd)}"
for f in llvm lld bison flex; do PATH="$(brew --prefix "$f")/bin:$PATH"; done
export PATH="$NXDK_DIR/bin:$PATH"
out="$repo/artifacts/serial"
mkdir -p "$out"
cp "$repo/test/serial/"{main.c,Makefile} "$out/"
make -C "$out" -j6
ls -l "$out/xbox-emu-serial.iso"
