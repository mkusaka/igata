#!/usr/bin/env bash
# Time the same checked Rust workloads across translator revisions.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --offline --locked --release -j1 --bin igata
fi
tool=${IGATA_BIN:-target/release/igata}
"$tool" compile tests/fixtures/passes.wat -o "$work/guest"
printf 'Kernel source bytes %s\n' "$(wc -c < "$work/guest/src/part0.rs")"
cp tests/fixtures/passes.in "$work/guest/src/main.rs"
cargo run --offline --release --quiet -j1 --manifest-path "$work/guest/Cargo.toml"
if [[ -n ${IGATA_SIZE_MODULE:-} ]]; then
    "$tool" compile "$IGATA_SIZE_MODULE" -o "$work/module"
    printf 'Additional module body bytes %s\n' "$(cat "$work"/module/src/part*.rs | wc -c)"
fi
