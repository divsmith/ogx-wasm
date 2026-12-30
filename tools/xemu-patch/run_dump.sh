#!/usr/bin/env bash
# Run the patched xemu once with the renderer dump enabled.
#
#   tools/xemu-patch/run_dump.sh <name> [xiso]
#
# Output: artifacts/xemu/<name>/dump/nv2a_dump.bin (gitignored, game-derived).
# Environment: XEMU_NV2A_DUMP_START (default 0), XEMU_NV2A_DUMP_FRAMES (3),
# XEMU_NV2A_DUMP_MAX_MB (512), AT (capture times in seconds, default 20),
# XEMU_SHOT_INTERVAL (default 3).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
name="${1:?usage: run_dump.sh <name> [xiso]}"
run="$repo/artifacts/xemu/$name"
out="$run/dump"

git -C "$repo" check-ignore -q "$out/nv2a_dump.bin" ||
    { echo "error: $out is not gitignored; refusing to dump" >&2; exit 1; }
mkdir -p "$out"

args=(--xemu "${XEMU_BIN:-$repo/../xbox-emu-ref/xemu-build/dist/xemu.app/Contents/MacOS/xemu}"
      --run-dir "$run" --shots-dir "$repo/reference/$name" --at "${AT:-20}")
[ $# -ge 2 ] && args+=(--dvd "$2")

XEMU_NV2A_DUMP="$out" XEMU_SHOT_INTERVAL="${XEMU_SHOT_INTERVAL:-3}" \
    python3 "$repo/tools/oracles/run_xemu.py" "${args[@]}"
python3 "$here/read_dump.py" "$out/nv2a_dump.bin"
