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
for suite in passes contiguous contiguous64 descending count64; do
    "$tool" compile "tests/fixtures/$suite.wat" -o "$work/$suite"
    printf '%s kernel source bytes %s\n' "$suite" "$(wc -c < "$work/$suite/src/part0.rs")"
    runner=$suite
    if [[ $suite == contiguous64 ]]; then runner=contiguous; fi
    cp "tests/fixtures/$runner.in" "$work/$suite/src/main.rs"
    cargo run --offline --release --quiet -j1 --manifest-path "$work/$suite/Cargo.toml"
done
if [[ -n ${IGATA_SIZE_MODULE:-} ]]; then
    "$tool" compile "$IGATA_SIZE_MODULE" -o "$work/module"
    printf 'Additional module body bytes %s\n' "$(cat "$work"/module/src/part*.rs | wc -c)"
fi
