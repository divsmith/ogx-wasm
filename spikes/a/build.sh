#!/bin/sh
# Builds the guest i386 flat binary and the interpreter WASM into target/.
set -eu
cd "$(dirname "$0")"
mkdir -p target/guest
SYS="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/host: //p')/bin"
CF="-target i386-unknown-none-elf -march=pentium3 -mno-sse -mno-mmx -mno-80387 -O2 -ffreestanding -fno-builtin -fno-pic -fno-vectorize -fno-slp-vectorize -fno-unroll-loops -fno-omit-frame-pointer"
clang $CF -c guest/start.S -o target/guest/start.o
clang $CF -c guest/guest.c -o target/guest/guest.o
"$SYS/rust-lld" -flavor gnu -T guest/link.ld --oformat binary -o target/guest/guest.bin target/guest/start.o target/guest/guest.o
RUSTFLAGS="-C target-feature=+atomics,+bulk-memory,+mutable-globals -C link-arg=--import-memory -C link-arg=--shared-memory -C link-arg=--max-memory=67108864 -C link-arg=--no-check-features -C link-arg=-zstack-size=65536" \
  cargo build --release --target wasm32-unknown-unknown --quiet
cp target/wasm32-unknown-unknown/release/spike_a_interp.wasm target/interp.wasm
