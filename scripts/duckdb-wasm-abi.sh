#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 1 ]]; then
    printf 'Usage: %s duckdb-wasm-1.32.0.tgz\n' "${0##*/}" >&2
    exit 2
fi

repo=$(cd "$(dirname "$0")/.." && pwd)
bin=${IGATA_BIN:-"$repo/target/debug/igata"}
if [[ ! -x "$bin" ]]; then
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

entry=duckdb_web_get_feature_flags
abi_status=0
node - "$wasm" "$entry" <<'JS' || abi_status=$?
const { readFileSync } = require('node:fs');
const [path, entry] = process.argv.slice(2);
const moduleInfo = new WebAssembly.Module(readFileSync(path));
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
JS

printf 'Attempting Igata compilation of %s\n' "$entry"
compile_status=0
"$bin" compile "$wasm" --entry "$entry" -o "$work/guest" || compile_status=$?
printf 'Node ABI check status: %d\nIgata compile status: %d\n' "$abi_status" "$compile_status"
if (( compile_status != 0 )); then
    exit "$compile_status"
fi
exit "$abi_status"
