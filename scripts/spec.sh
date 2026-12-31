#!/usr/bin/env bash
# Pinned WebAssembly/testsuite files are temporary test inputs.
set -euo pipefail
rev=8e2554a5363cfc97c12b99604cde12bd04c4e11c
if [[ -z "${IGATA_SPEC_DIR:-}" ]]; then
    export IGATA_CHECK_SPEC_TOTALS=1
    IGATA_SPEC_DIR=$(mktemp -d)
    trap 'rm -rf "$IGATA_SPEC_DIR"' EXIT
    workers=()
    while IFS= read -r name; do
        [[ "$name" == "${IGATA_SPEC_PREFIX:-}"* ]] || continue
        src="testsuite/$rev/$name.wast"
        if [[ $name == desc-* ]]; then
            src="custom-descriptors/99291ab1628bac3eace36e086744b5ec0c9ebedf/test/core/custom-descriptors/${name#desc-}.wast"
        fi
        if [[ $name == shared-* ]]; then
            src="shared-everything-threads/de560922268ca89fd3303776c5c1b8f123da2aec/test/core/shared-everything-threads/shared-everything-threads/$name.wast"
        fi
        if [[ $name == stack-* ]]; then
            src="stack-switching/f0b43efd4952e6520592e4d601f2c271ea6cd659/test/core/stack-switching/${name#stack-}.wast"
        fi
        if [[ $name == new-wide-arithmetic ]]; then
            src="wide-arithmetic/93d0a5a7f5a2e09671fd1a6f1320d6af97a10b0a/test/core/wide-arithmetic.wast"
        fi
        if [[ $name == new-basic || $name == new-threaded ]]; then
            src="acquire-release-atomics/c232051c97a5fd463698fcfe82fb63ba6eed0eb0/test/core/acquire-release-atomics/${name#new-}.wast"
        fi
        if [[ $name == link-binary-compact-imports ]]; then
            src="compact-import-section/c968af8596355ad5ba4f78a1d2b291bd136ca249/test/core/compact-import-section/binary-compact-imports.wast"
        fi
        if [[ $name == link-custom-page-sizes-invalid ]]; then
            src="custom-page-sizes/61c873a1860acad2772539164f284cc5110f1b1b/test/core/custom-page-sizes/custom-page-sizes-invalid.wast"
        fi
        if [[ $name == link-custom-page-sizes ]]; then
            src="custom-page-sizes/61c873a1860acad2772539164f284cc5110f1b1b/test/core/custom-page-sizes/custom-page-sizes.wast"
        fi
        if [[ $name == link-imports-compact ]]; then
            src="compact-import-section/c968af8596355ad5ba4f78a1d2b291bd136ca249/test/core/compact-import-section/imports-compact.wast"
        fi
        if [[ $name == link-ref_get_desc ]]; then
            src="custom-descriptors/99291ab1628bac3eace36e086744b5ec0c9ebedf/test/core/custom-descriptors/ref_get_desc.wast"
        fi
        if [[ $name == link-struct_new_desc ]]; then
            src="custom-descriptors/99291ab1628bac3eace36e086744b5ec0c9ebedf/test/core/custom-descriptors/struct_new_desc.wast"
        fi
        if [[ $name == link-exact-func-import ]]; then
            src="custom-descriptors/99291ab1628bac3eace36e086744b5ec0c9ebedf/test/core/custom-descriptors/exact-func-import.wast"
        fi
        mkdir -p "$(dirname "$IGATA_SPEC_DIR/$name.wast")"
        curl --fail --silent --show-error --retry 3 \
            "https://raw.githubusercontent.com/WebAssembly/$src" \
            -o "$IGATA_SPEC_DIR/$name.wast" &
        workers+=("$!")
        if (( ${#workers[@]} == 4 )); then
            for pid in "${workers[@]}"; do wait "$pid"; done
            workers=()
        fi
    done < tests/fixtures/spec-files.txt
    for pid in "${workers[@]}"; do wait "$pid"; done
fi
export IGATA_SPEC_DIR
cargo test --features components --locked -j1 --test spec -- --ignored --nocapture
