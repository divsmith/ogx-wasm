#!/bin/sh
# Build the corpus generator from the pinned xemu checkout and regenerate testdata.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
X=${XEMU_SRC:-/Users/parker/code/xbox-emu-ref/xemu}
G=$X/hw/xbox/nv2a/pgraph/glsl
obj=$here/../target/obj
mkdir -p "$obj" "$here/../testdata" "$here/../results"
inc="-I$here/stubs -I$X -I$X/include"
for f in common psh vsh vsh-ff vsh-prog geom; do
    cc -c -O1 -w $inc "$G/$f.c" -o "$obj/$f.o"
done
cc -c -O1 -w $inc "$here/link_stubs.c" -o "$obj/link_stubs.o"
cc -O1 -w $inc "$here/gen.c" "$obj"/*.o -o "$here/../target/gen"
rm -f "$here"/../testdata/*.glsl "$here/../testdata/manifest.json"
"$here/../target/gen" "$here/../testdata" 2> "$here/../results/gen.stderr.txt"
sort "$here/../results/gen.stderr.txt" | uniq -c
