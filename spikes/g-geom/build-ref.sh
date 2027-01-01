#!/bin/sh
# Build the native reference from the pinned xemu checkout and render every scene.
# Each run overwrites the files of the previous one; manifest.json lists the current set.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
c=$here/../c
X=${XEMU_SRC:-/Users/parker/code/xbox-emu-ref/xemu}
P=$X/hw/xbox/nv2a/pgraph
t=$here/target
mkdir -p "$t/obj" "$t/run"
inc="-I$c/harness/stubs -I$X -I$X/include -I$t"
for f in common psh vsh vsh-ff vsh-prog geom; do
    cc -c -O1 -w $inc "$P/glsl/$f.c" -o "$t/obj/$f.o"
done
cc -c -O1 -w $inc "$c/harness/link_stubs.c" -o "$t/obj/link_stubs.o"
# xemu's winding probe, without its includes.
sed '/^#include/d' "$P/gl/gpuprops.c" > "$t/gpuprops.inc"
cc -O1 -w $inc "$here/ref.c" "$t"/obj/*.o -framework OpenGL -o "$t/ref"
"$t/ref" "$t/run"
