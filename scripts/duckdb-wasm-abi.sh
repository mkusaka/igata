#!/usr/bin/env bash
set -euo pipefail

run_feature=0
query_abi=0
case ${1:-} in
    --run-feature) run_feature=1; shift ;;
    --query-abi) query_abi=1; shift ;;
esac
if [[ $# != 1 ]]; then
    printf 'Usage: %s [--run-feature|--query-abi] duckdb-wasm-1.32.0.tgz\n' "${0##*/}" >&2
    exit 2
fi

repo=$(cd "$(dirname "$0")/.." && pwd)
bin=${IGATA_BIN:-"$repo/target/debug/igata"}
if (( ! query_abi )) && [[ ! -x "$bin" ]]; then
    printf 'Igata executable unavailable. Build it or set IGATA_BIN.\n' >&2
    exit 2
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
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
if (( query_abi )); then
    node "$repo/scripts/workloads/duckdb-query-abi.cjs" "$wasm"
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
    const featureImports = imports.filter(item => item.name === 'duckdb_web_test_platform_feature');
    const [feature] = featureImports;
    if (featureImports.length !== 1 || feature.module !== 'env' || feature.kind !== 'function') {
        console.error('Strict invocation requires exactly one env.duckdb_web_test_platform_feature function import');
        process.exitCode = 1;
    }
    for (const item of imports) {
        if (item.kind === 'global' || item.kind === 'tag') {
            console.error(`Strict invocation has no verified binding for ${item.kind} ${item.module}.${item.name}`);
            process.exitCode = 1;
        }
    }
    // The Node module constructor validated the section framing above.
    for (let pos = 8; pos < wasm.length;) {
        const id = wasm[pos++];
        let size = 0;
        let shift = 0;
        let byte;
        do {
            byte = wasm[pos++];
            size += (byte & 0x7f) * 2 ** shift;
            shift += 7;
        } while (byte & 0x80);
        if (id === 8) {
            console.error('Strict invocation has no verified core start function');
            process.exitCode = 1;
            break;
        }
        pos += size;
    }
}
JS

printf 'Attempting Igata compilation of %s\n' "$entry"
compile_status=0
"$bin" compile "$wasm" --entry "$entry" -o "$work/guest" || compile_status=$?
printf 'Node ABI check status: %d\nIgata compile status: %d\n' "$abi_status" "$compile_status"
if (( compile_status != 0 )); then
    exit "$compile_status"
fi
if (( abi_status != 0 )); then
    exit "$abi_status"
fi
if (( run_feature )); then
    mkdir -p "$work/guest/tests"
    cp "$repo/scripts/workloads/duckdb-features.rs" "$work/guest/tests/features.rs"
    "${CARGO:-cargo}" test --offline --manifest-path "$work/guest/Cargo.toml" --test features
fi
