#!/usr/bin/env bash
# Exercise x86 instruction helpers in the WebAssembly core of v86.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
rev=051065e5ae815203a0a9038e01eefdf3c10519f1
digest=356557acee4184803109eceb66cbfc54f7b4f4b1221ad4e0fdca3c8e25688fb4
if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
    cp "$IGATA_WORKLOAD_DIR/v86.wasm" "$work/v86.wasm"
else
    curl -fsSL --retry 3 \
        "https://raw.githubusercontent.com/felixrieseberg/windows95/$rev/src/renderer/lib/build/v86.wasm" \
        -o "$work/v86.wasm"
fi
printf '%s  %s\n' "$digest" "$work/v86.wasm" | sha256sum --check --status
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --bin igata
fi
"${IGATA_BIN:-target/debug/igata}" compile "$work/v86.wasm" -o "$work/core" \
    --entry add16 --entry sub16 --entry getpf --entry get_eflags \
    --entry bsf32 --entry bsr32 --entry popcnt --entry rol32 --entry ror32
mkdir -p "$work/core/tests"
cp scripts/workloads/linux.rs "$work/core/tests/linux.rs"
cargo test --offline --manifest-path "$work/core/Cargo.toml" --test linux
