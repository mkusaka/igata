#!/usr/bin/env bash
# Compile the real C++ parser and formatter with the wasmify protobuf ABI.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
    cp "$IGATA_WORKLOAD_DIR/googlesql.wasm" "$work/googlesql.wasm"
else
    curl -fsSL --retry 3 https://github.com/goccy/googlesql-wasm/releases/download/v0.5.0/googlesql.wasm -o "$work/googlesql.wasm"
fi
printf '%s  %s\n' f2a0035e6937f7553ebc5924827272b54eb054d923f75ffb6099965ba9ac307c "$work/googlesql.wasm" | sha256sum --check --status
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --bin igata
fi
"${IGATA_BIN:-target/debug/igata}" compile "$work/googlesql.wasm" -o "$work/guest" --split-crates 256 --split 24 --jobs 2 \
    --entry _initialize --entry wasm_init --entry wasm_alloc --entry wasm_free \
    --entry w_0_5 --entry w_0_11 --entry w_765_0 --entry w_765_16 --entry w_766_6 --entry w_766_9 --entry w_380_31
mkdir -p "$work/guest/tests"
cp scripts/workloads/googlesql_parser.rs "$work/guest/tests/"
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
    export RUSTFLAGS="-Zthreads=1 -Zmir-opt-level=0 -C codegen-units=1 -C link-arg=-fuse-ld=mold"
fi
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo "${flags[@]}" test --offline -j"${IGATA_LARGE_JOBS:-1}" \
    --manifest-path "$work/guest/Cargo.toml" --test googlesql_parser
