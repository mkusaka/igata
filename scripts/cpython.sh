#!/usr/bin/env bash
# Full CPython command plus an explicit, read-only standard-library subset.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -n ${IGATA_CPYTHON_ZIP:-} ]]; then
    cp "$IGATA_CPYTHON_ZIP" "$work/python.zip"
else
    curl -fsSL --retry 3 https://github.com/brettcannon/cpython-wasi-build/releases/download/v3.15.3/python-3.15.3-wasi_sdk-33.zip -o "$work/python.zip"
fi
printf '%s  %s\n' 5c16423350e8ea3fc91d197ba17a3bff79e3ff17e4378c8e47f8f69be277ae09 "$work/python.zip" | sha256sum --check --status
unzip -p "$work/python.zip" python.wasm > "$work/python.wasm"
printf '%s  %s\n' 2b7e7e868a882c0ab926ff1c08ac0928c1185764267a56076588e6bdbac7c091 "$work/python.wasm" | sha256sum --check --status
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --bin igata
fi
"${IGATA_BIN:-target/debug/igata}" compile "$work/python.wasm" -o "$work/guest" --entry _start --split-crates 256 --split 32 --jobs 2
mkdir -p "$work/guest/tests"
cp scripts/workloads/{cpython_wasi.rs,python-sandbox.rs,program.py} "$work/guest/tests/"
unzip -qq "$work/python.zip" 'lib/python3.15/*.py' -d "$work/guest/tests"
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
    export RUSTFLAGS="-Zthreads=1 -Zmir-opt-level=0 -C codegen-units=1 -C link-arg=-fuse-ld=mold"
fi
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo "${flags[@]}" test --offline -j"${IGATA_LARGE_JOBS:-1}" \
    --manifest-path "$work/guest/Cargo.toml" --test cpython_wasi
