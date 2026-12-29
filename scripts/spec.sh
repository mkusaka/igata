#!/usr/bin/env bash
# Pinned WebAssembly/testsuite files are temporary test inputs.
set -euo pipefail
rev=8e2554a5363cfc97c12b99604cde12bd04c4e11c
if [[ -z "${IGATA_SPEC_DIR:-}" ]]; then
    IGATA_SPEC_DIR=$(mktemp -d)
    trap 'rm -rf "$IGATA_SPEC_DIR"' EXIT
    for name in i32 i64 f32 f64 conversions br_if br_table loop; do
        curl --fail --silent --show-error --retry 3 \
            "https://raw.githubusercontent.com/WebAssembly/testsuite/$rev/$name.wast" \
            -o "$IGATA_SPEC_DIR/$name.wast"
    done
fi
export IGATA_SPEC_DIR
cargo test --locked -j1 --test spec -- --ignored --nocapture
