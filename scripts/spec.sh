#!/usr/bin/env bash
# Pinned WebAssembly/testsuite files are temporary test inputs.
set -euo pipefail
rev=8e2554a5363cfc97c12b99604cde12bd04c4e11c
if [[ -z "${IGATA_SPEC_DIR:-}" ]]; then
    IGATA_SPEC_DIR=$(mktemp -d)
    trap 'rm -rf "$IGATA_SPEC_DIR"' EXIT
    while IFS= read -r name; do
        [[ "$name" == "${IGATA_SPEC_PREFIX:-}"* ]] || continue
        src="testsuite/$rev/$name.wast"
        if [[ $name == desc-* ]]; then
            src="custom-descriptors/99291ab1628bac3eace36e086744b5ec0c9ebedf/test/core/custom-descriptors/${name#desc-}.wast"
        fi
        if [[ $name == stack-* ]]; then
            src="stack-switching/f0b43efd4952e6520592e4d601f2c271ea6cd659/test/core/stack-switching/${name#stack-}.wast"
        fi
        if [[ $name == new-wide-arithmetic ]]; then
            src="wide-arithmetic/93d0a5a7f5a2e09671fd1a6f1320d6af97a10b0a/test/core/wide-arithmetic.wast"
        fi
        if [[ $name == new-basic ]]; then
            src="acquire-release-atomics/c232051c97a5fd463698fcfe82fb63ba6eed0eb0/test/core/acquire-release-atomics/basic.wast"
        fi
        curl --fail --silent --show-error --retry 3 \
            "https://raw.githubusercontent.com/WebAssembly/$src" \
            -o "$IGATA_SPEC_DIR/$name.wast"
    done < tests/fixtures/spec-files.txt
fi
export IGATA_SPEC_DIR
cargo test --locked -j1 --test spec -- --ignored --nocapture
