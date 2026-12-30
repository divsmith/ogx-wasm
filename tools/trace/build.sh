#!/usr/bin/env bash
# Build the trace xemu: a copy of the oracle build tree plus 0001-xtrace*.patch.
#
#   tools/trace/build.sh
#
# Never modifies XEMU_BUILD (the oracle tree built by tools/xemu-patch/build.sh).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
ref="$(cd "${XEMU_REF:-$repo/../xbox-emu-ref}" && pwd)"
base="${XEMU_BUILD:-$ref/xemu-build}"
work="$repo/artifacts/trace/xemu-src"

if [ ! -d "$work" ]; then
    mkdir -p "$(dirname "$work")"
    # macos-libs contains one unreadable setuid helper that the build never uses.
    cp -cR "$base" "$work" || true
    rm -rf "$work/build" "$work/dist"
fi

for p in "$here"/0*.patch; do
    if patch -d "$work" -p1 -R -f --dry-run <"$p" >/dev/null 2>&1; then
        echo "already applied: $(basename "$p")"
    else
        patch -d "$work" -p1 -f <"$p"
    fi
done

cd "$work"
PATH="$ref/pyenv/bin:$PATH" ./build.sh "$@"
exe="$work/dist/xemu.app/Contents/MacOS/xemu"
while [ "$(otool -l "$exe" | grep -A2 LC_RPATH | grep -c '@executable_path/../Libraries/')" -gt 1 ]; do
    install_name_tool -delete_rpath "@executable_path/../Libraries/$(uname -m)/" "$exe"
done
codesign --force --sign - --preserve-metadata=entitlements "$exe"
echo "built: $exe"
