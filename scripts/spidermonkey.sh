#!/usr/bin/env bash
# Compile just the Core ABI sample exports from an unmodified StarlingMonkey.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
input="$work/starlingmonkey.wasm"
if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
    cp "$IGATA_WORKLOAD_DIR/starlingmonkey.wasm" "$input"
else
    curl -fsSL --retry 3 \
        'https://registry.npmjs.org/@bytecodealliance/componentize-js/-/componentize-js-0.25.1.tgz' \
        -o "$work/embedding.tgz"
    printf '%s  %s\n' 9244bb5adce96093a622a2fd3c2040a6eeedf2596240f912041876914aa0eb49 \
        "$work/embedding.tgz" | sha256sum --check --status
    tar xOf "$work/embedding.tgz" package/lib/starlingmonkey_embedding.wasm > "$input"
fi
printf '%s  %s\n' 241ba628850a3885b10996b359b454cbda580346a896086f53420b6b69069d66 \
    "$input" | sha256sum --check --status
bin=${IGATA_BIN:-target/debug/igata}
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --quiet --locked -j1 --bin igata
fi
"$bin" inspect "$input"
project="$work/guest"
"$bin" compile "$input" -o "$project" \
    --entry coreabi_sample_i32 --entry coreabi_sample_f32 --entry coreabi_sample_f64
mkdir -p "$project/tests"
cp scripts/workloads/spidermonkey.rs "$project/tests/embedding.rs"
node - "$input" > "$project/tests/reference.txt" <<'JS'
const m = new WebAssembly.Module(require("fs").readFileSync(process.argv[2]));
const imports = {};
for (const {module, name} of WebAssembly.Module.imports(m)) {
    (imports[module] ??= {})[name] = () => { throw Error(name); };
}
const {exports: vm} = new WebAssembly.Instance(m, imports);
const memory = new DataView(vm.memory.buffer);
let state = 12345;
for (const [kind, argc] of [["i32", 1], ["f32", 3], ["f64", 4]]) {
    const addr = 4096 + (argc + 1) * 8;
    for (let i = 0; i < 1024; ++i) {
        state = (Math.imul(state, 1664525) + 1013904223) | 0;
        if (kind === "i32") memory.setBigInt64(addr, BigInt(state), true);
        else memory.setFloat64(addr, i === 0 ? -0 : state / 97, true);
        const bits = memory.getBigUint64(addr, true);
        const name = "coreabi_sample_" + kind;
        const result = vm[name](0, argc, 4096);
        console.log(name, argc, bits.toString(), result, memory.getBigUint64(4096, true).toString());
    }
}
JS
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
    cargo test --quiet --offline -j1 --manifest-path "$project/Cargo.toml" --test embedding
