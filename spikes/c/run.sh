#!/bin/sh
# Spike C: build generator, corpus, glslang/naga WASM, then measure in Chrome.
set -eu
cd "$(dirname "$0")"
mkdir -p target results
./harness/build.sh
./glslang-wasm/build.sh
CARGO_TARGET_DIR="$PWD/target/naga" cargo build --release --locked --target wasm32-unknown-unknown \
    --manifest-path naga-wasm/Cargo.toml
cp target/naga/wasm32-unknown-unknown/release/naga_wasm.wasm target/naga.wasm
CARGO_TARGET_DIR="$PWD/target/check" cargo build --release --manifest-path check/Cargo.toml
node run.mjs > results/run.txt || { cat results/run.txt; exit 1; }
cat results/run.txt
