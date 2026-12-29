#!/usr/bin/env bash
# Compile the real WASI SDK pthread implementation and execute its Rust output.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${WASI_SDK_PATH:?set WASI_SDK_PATH to a WASI SDK with wasm32-wasip1-threads}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$WASI_SDK_PATH/bin/clang" --target=wasm32-wasip1-threads -pthread -O2 \
    -Wl,--import-memory -Wl,--export=wasi_thread_start -Wl,--max-memory=33554432 \
    -Wl,--strip-all scripts/workloads/pthreads.c -o "$work/threads.wasm"
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --bin igata
fi
"${IGATA_BIN:-target/debug/igata}" compile "$work/threads.wasm" -o "$work/guest" --split-crates 6
mkdir -p "$work/guest/tests"
cp scripts/workloads/pthreads.rs "$work/guest/tests/threads.rs"
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
fi
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
    cargo "${flags[@]}" test --offline -j1 --manifest-path "$work/guest/Cargo.toml" --test threads
