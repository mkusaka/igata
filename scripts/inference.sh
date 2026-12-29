#!/usr/bin/env bash
# Compile the single-thread llama.cpp distribution without executing npm scripts.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -n ${IGATA_LLAMA_ARCHIVE:-} ]]; then
    cp "$IGATA_LLAMA_ARCHIVE" "$work/guest.tgz"
else
    curl -fsSL --retry 3 https://registry.npmjs.org/@wllama/wllama/-/wllama-2.3.7.tgz -o "$work/guest.tgz"
fi
echo "297109c76215c7457c230527fe8f930aa578897156c06df2da6cf7e393ee0233  $work/guest.tgz" | sha256sum -c -
tar xOzf "$work/guest.tgz" package/esm/single-thread/wllama.wasm > "$work/guest.wasm"
echo "529c780d43cb57cb9ac7ef4c42e16463afb0b2dec4ecaae9a6df8179c435fd71  $work/guest.wasm" | sha256sum -c -
if [[ -n ${IGATA_MODEL:-} ]]; then
    cp "$IGATA_MODEL" "$work/image.gguf"
else
    curl -fsSL --retry 3 https://huggingface.co/ggml-org/models/resolve/499bc8821c6b12b4e53c5bffcb21ec206f212d81/tinyllamas/stories260K.gguf -o "$work/image.gguf"
fi
echo "270cba1bd5109f42d03350f60406024560464db173c0e387d91f0426d3bd256d  $work/image.gguf" | sha256sum -c -
if [[ -z ${IGATA_BIN:-} ]]; then cargo build --locked --bin igata; fi
"${IGATA_BIN:-target/debug/igata}" compile "$work/guest.wasm" -o "$work/guest" --jobs 2 --split-crates 192 --split 10
mkdir "$work/guest/tests"
cp scripts/workloads/inference.rs "$work/guest/tests/"
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
    export RUSTFLAGS="-Zthreads=1 -Zmir-opt-level=0 -C codegen-units=1 -C link-arg=-fuse-ld=mold"
fi
IGATA_MODEL="$work/image.gguf" CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
    cargo "${flags[@]}" test --manifest-path "$work/guest/Cargo.toml" --offline -j"${IGATA_LARGE_JOBS:-1}" --test inference
