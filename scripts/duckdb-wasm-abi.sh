#!/usr/bin/env bash
set -euo pipefail

run_feature=0
relocations=0
query_abi=0
query_check=0
constructors=0
prepare_dir=
forward=0
case ${1:-} in
    --run-constructors) constructors=1; shift ;;
    --prepare-constructors)
        if [[ $# != 3 || -z ${2:-} ]]; then
            echo 'Expected fresh constructor output directory and archive' >&2
            exit 2
        fi
        constructors=1; prepare_dir=$2; shift 2 ;;
    --run-relocations) run_feature=1; relocations=1; shift ;;
    --run-feature) run_feature=1; shift ;;
    --check-forwarded-query) query_check=1; forward=1; shift ;;
    --check-query) query_check=1; shift ;;
    --query-abi) query_abi=1; shift ;;
esac
if [[ $# != 1 ]]; then
    printf 'Usage: %s [--run-feature|--run-relocations|--run-constructors|--prepare-constructors DIR|--query-abi|--check-query|--check-forwarded-query] duckdb-wasm-1.32.0.tgz\n' "${0##*/}" >&2
    exit 2
fi

repo=$(cd "$(dirname "$0")/.." && pwd)
bin=${IGATA_BIN:-"$repo/target/debug/igata"}
if (( ! query_abi )) && [[ ! -x "$bin" ]]; then
    printf 'Igata executable unavailable. Build it or set IGATA_BIN.\n' >&2
    exit 2
fi

if [[ -n "$prepare_dir" ]]; then
    mkdir -- "$prepare_dir"
    work=$(cd "$prepare_dir" && pwd -P)
else
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
fi
archive="$work/duckdb-wasm-1.32.0.tgz"
wasm="$work/duckdb-mvp.wasm"
cat < "$1" > "$archive"

node - "$archive" <<'JS'
const { createHash } = require('node:crypto');
const { createReadStream } = require('node:fs');
const expected = 'IewXTNYEjsZCPE9weUWgtjGxUlMRo7qhX0GF6tq/KjK8bnY+RAl4cyUdYUfcdzbyb4b9ZxPC+FOsCcxgaKFWMg==';

async function verify() {
    const hash = createHash('sha512');
    for await (const chunk of createReadStream(process.argv[2])) {
        hash.update(chunk);
    }
    if (hash.digest('base64') !== expected) {
        throw new Error('DuckDB-Wasm 1.32.0 tarball does not match the pinned SHA-512');
    }
}

verify().catch(error => {
    console.error(error.message);
    process.exitCode = 1;
});
JS

tar -xOf "$archive" package/dist/duckdb-mvp.wasm > "$wasm"
if (( constructors )); then
    node "$repo/scripts/workloads/duckdb-reference.cjs" --capture-constructors "$work" "$archive"
    node "$repo/scripts/workloads/duckdb-link-fixture.cjs" "$archive" "$work"
    args=(--entry __wasm_apply_data_relocs --entry __wasm_call_ctors)
    while IFS= read -r field; do
        args+=(--forward-invoke "$field")
    done < "$work/ctor-invokes"
    "$bin" compile "$wasm" --split-crates 256 --jobs 1 -o "$work/guest" "${args[@]}"
    mkdir -p "$work/guest/tests"
    cp "$work"/{loader.tsv,linked.tsv,before-ctors-bindings.tsv,after-ctors-bindings.tsv,guest-slots.tsv,ctor-host-calls.tsv} "$work/guest/tests/"
    mv "$work"/{before-ctors.bin,after-ctors.bin} "$work/guest/tests/"
    cp "$repo/scripts/workloads/"{duckdb-constructors.rs,duckdb-init-host.rs,duckdb-loader-host.rs,duckdb-table-fixture.rs} "$work/guest/tests/"
    if [[ -n "$prepare_dir" ]]; then
        printf 'Prepared reference fixture and generated constructor guest.\n'
        exit
    fi
    CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 "${CARGO:-cargo}" test \
        --offline -j1 --manifest-path "$work/guest/Cargo.toml" --test duckdb-constructors
    exit
fi

if (( query_abi || query_check )); then
    node "$repo/scripts/workloads/duckdb-query-abi.cjs" "$wasm"
    if (( query_check )); then
        exports=(
            __wasm_apply_data_relocs __wasm_call_ctors
            duckdb_web_open duckdb_web_connect duckdb_web_query_run_buffer
            duckdb_web_clear_response duckdb_web_disconnect malloc free
        )
        args=()
        for name in "${exports[@]}"; do args+=(--entry "$name"); done
        if (( forward )); then
            node "$repo/scripts/workloads/duckdb-reference.cjs" --capture-invokes "$work/invokes" "$archive"
            while IFS= read -r field; do
                args+=(--forward-invoke "$field")
            done < "$work/invokes"
        fi
        "$bin" compile "$wasm" --split-crates 256 -o "$work/guest" "${args[@]}"
        CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 "${CARGO:-cargo}" check \
            --offline -j1 --manifest-path "$work/guest/Cargo.toml"
    fi
    exit
fi

entry=duckdb_web_get_feature_flags
abi_status=0
node - "$wasm" "$entry" "$run_feature" <<'JS' || abi_status=$?
const { readFileSync } = require('node:fs');
const [path, entry, runFeature] = process.argv.slice(2);
const wasm = readFileSync(path);
const moduleInfo = new WebAssembly.Module(wasm);
const imports = WebAssembly.Module.imports(moduleInfo);
const exports = WebAssembly.Module.exports(moduleInfo);
const namespaces = new Map();
for (const { module, kind } of imports) {
    const key = `${module} (${kind})`;
    namespaces.set(key, (namespaces.get(key) ?? 0) + 1);
}
console.log(`Imports: ${imports.length}`);
for (const [key, count] of namespaces) {
    console.log(`  ${key}: ${count}`);
}
console.log(`Exports: ${exports.length}`);
console.log(`dylink.0 sections: ${WebAssembly.Module.customSections(moduleInfo, 'dylink.0').length}`);
if (!imports.length || !exports.some(item => item.name === entry && item.kind === 'function')) {
    console.error(`Expected imports and a function export named ${entry}`);
    process.exitCode = 1;
}

if (runFeature === '1') {
    const featureImports = imports.filter(item => item.kind === 'function' && item.name === 'duckdb_web_test_platform_feature');
    const [feature] = featureImports;
    if (featureImports.length !== 1 || feature.module !== 'env') {
        console.error('Strict invocation requires exactly one env.duckdb_web_test_platform_feature function import');
        process.exitCode = 1;
    }
    if (imports.some(item => item.kind === 'tag')) {
        throw new Error('Unexpected imported tag in the pinned MVP module');
    }
}
JS

extra=()
if (( relocations )); then
    node "$repo/scripts/workloads/duckdb-reference.cjs" --capture-relocations "$work" "$archive"
    extra+=(--entry __wasm_apply_data_relocs)
elif (( run_feature )); then
    node "$repo/scripts/workloads/duckdb-reference.cjs" --capture-bindings "$work/loader.tsv" "$archive"
fi

printf 'Attempting Igata compilation of %s\n' "$entry"
compile_status=0
"$bin" compile "$wasm" --entry "$entry" "${extra[@]}" -o "$work/guest" || compile_status=$?
printf 'Node ABI check status: %d\nIgata compile status: %d\n' "$abi_status" "$compile_status"
if (( compile_status != 0 )); then
    exit "$compile_status"
fi
if (( abi_status != 0 )); then
    exit "$abi_status"
fi
if (( run_feature )); then
    mkdir -p "$work/guest/tests"
    cp "$work/loader.tsv" "$work/guest/tests/"
    cp "$repo/scripts/workloads/duckdb-features.rs" "$work/guest/tests/features.rs"
    if (( relocations )); then
        mv "$work"/{linked.tsv,before.bin,after.bin,duckdb-sum.arrow} "$work/guest/tests/"
        cp "$repo/scripts/workloads/duckdb-relocations.rs" "$work/guest/tests/relocations.rs"
        cp "$repo/scripts/workloads/"{duckdb-arrow.rs,duckdb-arrow-tests.rs,duckdb-query.rs,duckdb-sum.sql} "$work/guest/tests/"
        printf '%s\n' '#[path = "duckdb-arrow-tests.rs"] mod arrow_tests;' >> "$work/guest/tests/features.rs"
        echo 'mod relocations;' >> "$work/guest/tests/features.rs"
    fi
    "${CARGO:-cargo}" test --offline --manifest-path "$work/guest/Cargo.toml" --test features
fi
