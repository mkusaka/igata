#!/usr/bin/env bash
# Execute JavaScript while initializing the real SpiderMonkey engine.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
input="$work/starlingmonkey.wasm"
if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
    cp "$IGATA_WORKLOAD_DIR/starlingmonkey.wasm" "$input"
else
    curl -fsSL --retry 3 \
        'https://registry.npmjs.org/@bytecodealliance/componentize-js/-/componentize-js-0.25.1.tgz' \
        -o "$work/embedding.tgz"
    printf '%s  %s\n' 9244bb5adce96093a622a2fd3c2040a6eeedf2596240f912041876914aa0eb49 \
        "$work/embedding.tgz" | sha256sum --check --status
    tar xOf "$work/embedding.tgz" package/lib/starlingmonkey_embedding.wasm > "$input"
fi
printf '%s  %s\n' 241ba628850a3885b10996b359b454cbda580346a896086f53420b6b69069d66 \
    "$input" | sha256sum --check --status
bin=${IGATA_BIN:-target/debug/igata}
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --quiet --locked -j1 --bin igata
fi
"$bin" inspect "$input"
project="$work/engine"
"$bin" compile "$input" -o "$project" --jobs 2 --split 20 --split-crates 256 \
    --entry _initialize --entry wizer-initialize --entry check_init
mkdir -p "$project/tests"
cp scripts/workloads/{engine.rs,engine.js} "$project/tests/"
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
    export RUSTFLAGS="-Zthreads=1 -Zmir-opt-level=0 -C codegen-units=1 -C link-arg=-fuse-ld=mold"
fi
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo "${flags[@]}" test --offline -j"${IGATA_LARGE_JOBS:-1}" \
    --manifest-path "$project/Cargo.toml" --test engine
