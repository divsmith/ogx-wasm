#!/usr/bin/env bash
# Apply the oracle patches to a copy of the pinned xemu checkout and build it.
#
#   tools/xemu-patch/build.sh
#
# Environment:
#   XEMU_SRC    pristine checkout at the pinned commit (default ../xbox-emu-ref/xemu)
#   XEMU_BUILD  working copy that gets patched and built (default ../xbox-emu-ref/xemu-build)
#   PYTHON      python3.12 used to create the build venv
#
# Needs Xcode command line tools, ninja, pkg-config and python@3.12. xemu's own
# build.sh downloads its macOS libraries and meson subprojects (network needed).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
pin=aebf21894f2b7260e736827943f7e1d8d9b041bd
src="${XEMU_SRC:-$repo/../xbox-emu-ref/xemu}"
work="${XEMU_BUILD:-$repo/../xbox-emu-ref/xemu-build}"
python="${PYTHON:-/opt/homebrew/bin/python3.12}"

head="$(git -C "$src" rev-parse HEAD)"
[ "$head" = "$pin" ] || { echo "error: $src is at $head, expected $pin" >&2; exit 1; }

if [ ! -d "$work" ]; then
    cp -cR "$src" "$work" 2>/dev/null || cp -R "$src" "$work"
fi

for p in "$here"/0*.patch; do
    if patch -d "$work" -p1 -R -f --dry-run <"$p" >/dev/null 2>&1; then
        echo "already applied: $(basename "$p")"
    else
        patch -d "$work" -p1 -f <"$p"
    fi
done

# xemu's build scripts need PyYAML, and its library downloader fails under
# Python >= 3.14 (tarfile's default extraction filter rejects an absolute link).
venv="$work/../pyenv"
if [ ! -x "$venv/bin/python3" ]; then
    "$python" -m venv "$venv"
    "$venv/bin/pip" install -q pyyaml==6.0.5
fi

cd "$work"
PATH="$(cd "$venv/bin" && pwd):$PATH" ./build.sh "$@"
exe="$work/dist/xemu.app/Contents/MacOS/xemu"
# dylibbundler leaves a duplicate LC_RPATH, which current dyld refuses to load.
while [ "$(otool -l "$exe" | grep -A2 LC_RPATH | grep -c '@executable_path/../Libraries/')" -gt 1 ]; do
    install_name_tool -delete_rpath "@executable_path/../Libraries/$(uname -m)/" "$exe"
done
codesign --force --sign - --preserve-metadata=entitlements "$exe"
echo "built: $exe"
