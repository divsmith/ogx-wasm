#!/bin/sh
# Build glslang at the revision pinned by xemu's subprojects/glslang.wrap to WASM.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
X=${XEMU_SRC:-/Users/parker/code/xbox-emu-ref/xemu}
REF=${GLSLANG_REF_DIR:-/Users/parker/code/xbox-emu-ref/glslang-spike-c}
rev=$(sed -n 's/^revision = //p' "$X/subprojects/glslang.wrap")
mkdir -p "$REF" "$here/../target"
if [ ! -d "$REF/src" ]; then
    git init -q "$REF/src"
    git -C "$REF/src" remote add origin https://github.com/KhronosGroup/glslang
    git -C "$REF/src" fetch -q --depth 1 origin "$rev"
    git -C "$REF/src" checkout -q FETCH_HEAD
fi
test "$(git -C "$REF/src" rev-parse HEAD)" = "$rev"
if [ ! -f "$REF/build/build.ninja" ]; then
    emcmake cmake -S "$REF/src" -B "$REF/build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
        -DENABLE_OPT=OFF -DENABLE_HLSL=OFF -DENABLE_GLSLANG_BINARIES=OFF \
        -DGLSLANG_TESTS=OFF -DBUILD_SHARED_LIBS=OFF -DENABLE_PCH=OFF > "$REF/cmake.log"
fi
ninja -C "$REF/build" > "$REF/ninja.log"
# resource_limits: taken verbatim from xemu's glsl.c.
sed -n '/^static const glslang_resource_t/,/} };$/p' "$X/hw/xbox/nv2a/pgraph/vk/glsl.c" \
    > "$here/../target/resource_limits.inc"
emcc -O3 -I"$REF/src" -I"$REF/build/include" -I"$here/../target" -c "$here/shim.c" \
    -o "$here/../target/shim.o"
em++ -O3 "$here/../target/shim.o" \
    -Wl,--start-group "$REF/build/glslang/libglslang.a" "$REF/build/SPIRV/libSPIRV.a" \
    "$REF/build/glslang/libMachineIndependent.a" "$REF/build/glslang/libGenericCodeGen.a" \
    "$REF/build/glslang/OSDependent/Unix/libOSDependent.a" -Wl,--end-group \
    -sMODULARIZE=1 -sEXPORT_ES6=1 -sENVIRONMENT=worker,node -sALLOW_MEMORY_GROWTH=1 \
    -sSTACK_SIZE=2MB -sINITIAL_MEMORY=32MB -sFILESYSTEM=0 \
    -sEXPORTED_FUNCTIONS=_glslang_shim_init,_glslang_shim_compile,_glslang_shim_result,_glslang_shim_result_len,_malloc,_free \
    -sEXPORTED_RUNTIME_METHODS=HEAPU8 \
    -o "$here/../target/glslang.mjs"
