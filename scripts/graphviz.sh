#!/usr/bin/env bash
# Recompute each SVG in V8 before comparing Igata's output byte for byte.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
    cp "$IGATA_WORKLOAD_DIR/graphviz.wasm" "$work/graphviz.wasm"
else
    curl -fsSL --retry 3 https://raw.githubusercontent.com/goccy/go-graphviz/76e04975df88d41930377420c9a3170ef0031379/internal/wasm/graphviz.wasm -o "$work/graphviz.wasm"
fi
printf '%s  %s\n' 7cc5b0a5f176aeaa69760ed5dc3282ceda2b1b04229b22de77bb0a5eab45578e "$work/graphviz.wasm" | sha256sum --check --status
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --bin igata
fi
"${IGATA_BIN:-target/debug/igata}" compile "$work/graphviz.wasm" -o "$work/guest" --split-crates 128 --split 23 --jobs 2 \
    --entry __wasm_call_ctors --entry gvContext --entry gvAddLibrary --entry malloc --entry free \
    --entry agmemread --entry gvLayout --entry gvRenderData --entry gvFreeRenderData \
    --entry gvFreeLayout --entry agclose --entry gvFreeContext
mkdir -p "$work/guest/tests"
cp scripts/workloads/graphviz_svg.rs "$work/guest/tests/"
node scripts/workloads/graphviz.cjs "$work/graphviz.wasm" "$work/guest/tests"
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
    export RUSTFLAGS="-Zthreads=1 -Zmir-opt-level=0 -C codegen-units=1 -C link-arg=-fuse-ld=mold"
fi
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo "${flags[@]}" test --offline -j"${IGATA_LARGE_JOBS:-1}" \
    --manifest-path "$work/guest/Cargo.toml" --test graphviz_svg
