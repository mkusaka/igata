#!/usr/bin/env bash
# Compile the real C++ parser, formatter and analyzer with the wasmify protobuf ABI.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
    cp "$IGATA_WORKLOAD_DIR/tzdata.whl" "$work/tzdata.whl"
    cp "$IGATA_WORKLOAD_DIR/googlesql.wasm" "$work/googlesql.wasm"
else
    curl -fsSL --retry 3 https://files.pythonhosted.org/packages/5c/23/c7abc0ca0a1526a0774eca151daeb8de62ec457e77262b66b359c3c7679e/tzdata-2025.2-py2.py3-none-any.whl -o "$work/tzdata.whl"
    curl -fsSL --retry 3 https://github.com/goccy/googlesql-wasm/releases/download/v0.5.0/googlesql.wasm -o "$work/googlesql.wasm"
fi
printf '%s  %s\n' f2a0035e6937f7553ebc5924827272b54eb054d923f75ffb6099965ba9ac307c "$work/googlesql.wasm" | sha256sum --check --status
printf '%s  %s\n' 1a403fada01ff9221ca8044d701868fa132215d84beb92242d9acd2147f667a8 "$work/tzdata.whl" | sha256sum --check --status
unzip -p "$work/tzdata.whl" tzdata/zoneinfo/America/Los_Angeles > "$work/Los_Angeles"
printf '%s  %s\n' 200d05754f6d83a371cf408d7085125797657b3b0bebeba1e508cffe86a3e5c8 "$work/Los_Angeles" | sha256sum --check --status
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --bin igata
fi
"${IGATA_BIN:-target/debug/igata}" compile "$work/googlesql.wasm" -o "$work/guest" --split-crates 256 --split 24 --jobs 2 \
    --entry _initialize --entry wasm_init --entry wasm_alloc --entry wasm_free \
    --entry w_0_0 --entry w_615_7 --entry w_1247_17 --entry w_1570_158 --entry w_1570_140 \
    --entry w_1570_137 --entry w_1570_155 --entry w_1570_121 --entry w_1570_118 \
    --entry w_0_2 --entry w_611_0 --entry w_611_87 --entry w_615_9 --entry w_615_12 --entry w_1293_23 \
    --entry w_1482_0 --entry w_1482_129 --entry w_1561_0 --entry w_1561_69 \
    --entry w_1482_3 --entry w_1482_79 --entry w_1561_34 --entry w_1485_0 --entry w_1520_0 --entry w_1520_4 --entry w_1520_30 \
    --entry w_1335_13 --entry w_1335_17 --entry w_1307_8 --entry w_1307_6 --entry w_915_8 --entry w_1375_13 \
    --entry w_1421_12 --entry w_1421_40 --entry w_1333_9 --entry w_1333_13 --entry w_929_8 --entry w_929_10 \
    --entry w_1087_8 --entry w_1087_10 --entry w_925_6 --entry w_1102_22 --entry w_1102_12 --entry w_700_31 \
    --entry w_802_22 --entry w_802_14 --entry w_802_34 --entry w_1295_8 --entry w_797_28 --entry w_797_30 --entry w_797_34 \
    --entry w_1245_8 --entry w_1245_10 --entry w_1245_14 --entry w_1305_9 --entry w_1305_13 \
    --entry w_1303_12 --entry w_1303_14 --entry w_1303_18 --entry w_1243_13 --entry w_1243_15 --entry w_1243_17 --entry w_1243_29 \
    --entry w_0_5 --entry w_0_11 --entry w_765_0 --entry w_765_16 --entry w_766_6 --entry w_766_9 --entry w_380_31
mkdir -p "$work/guest/tests"
cp "$work/Los_Angeles" scripts/workloads/googlesql_{parser,execute}.rs "$work/guest/tests/"
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
    export RUSTFLAGS="-Zthreads=1 -Zmir-opt-level=0 -C codegen-units=1 -C link-arg=-fuse-ld=mold"
fi
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo "${flags[@]}" test --offline -j"${IGATA_LARGE_JOBS:-1}" \
    --manifest-path "$work/guest/Cargo.toml" --test googlesql_parser
