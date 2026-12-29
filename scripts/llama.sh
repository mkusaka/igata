#!/usr/bin/env bash
# Only the single-threaded WebAssembly member is extracted. No package scripts run.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
bin=${IGATA_BIN:-target/debug/igata}
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --bin igata
fi
archive=$work/wllama.tgz
wasm=$work/wllama.wasm
if [[ -n ${IGATA_LLAMA_ARCHIVE:-} ]]; then
    cp "$IGATA_LLAMA_ARCHIVE" "$archive"
else
    curl --fail --silent --show-error --retry 2 --max-time 60 \
        https://registry.npmjs.org/@wllama/wllama/-/wllama-2.3.7.tgz -o "$archive"
fi
printf '%s  %s\n' 297109c76215c7457c230527fe8f930aa578897156c06df2da6cf7e393ee0233 "$archive" | sha256sum --check --status
tar -xOzf "$archive" package/esm/single-thread/wllama.wasm > "$wasm"
printf '%s  %s\n' 529c780d43cb57cb9ac7ef4c42e16463afb0b2dec4ecaae9a6df8179c435fd71 "$wasm" | sha256sum --check --status
"$bin" inspect "$wasm"
node - "$wasm" <<'JS'
const assert = require('node:assert/strict');
const mod = new WebAssembly.Module(require('node:fs').readFileSync(process.argv[2]));
const imports = Object.create(null);
for (const { module, name, kind } of WebAssembly.Module.imports(mod)) {
    assert.equal(kind, 'function');
    (imports[module] ??= Object.create(null))[name] = () => { throw Error('unexpected import'); };
}
const e = new WebAssembly.Instance(mod, imports).exports;
const sizes = [1, 16, 17, 64, 4096];
const initial = e.J();
assert.equal(initial, 847200);
assert.deepEqual(sizes.map(n => e.E(64, n)), [847232, 847296, 847360, 847424, 847552]);
assert.deepEqual(sizes.map(n => e.I(n)), [847184, 847168, 847136, 847072, 842976]);
e.H(initial);
assert.equal(e.J(), initial);
JS
"$bin" compile "$wasm" -o "$work/guest" --entry E --entry H --entry I --entry J --jobs 1
mkdir "$work/guest/tests"
cp scripts/workloads/llama.rs "$work/guest/tests/llama.rs"
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
fi
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
    cargo "${flags[@]}" test --offline -j1 --manifest-path "$work/guest/Cargo.toml" --test llama
