#!/usr/bin/env bash
# Run a real RV32 no-MMU Linux kernel under a translated WebAssembly CPU.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

get() {
    local name=$1 digest=$2 url=$3
    if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
        cp "$IGATA_WORKLOAD_DIR/$name" "$work/$name"
    else
        curl --fail --silent --show-error --location --retry 3 --max-time 90 "$url" -o "$work/$name"
    fi
    printf '%s  %s\n' "$digest" "$work/$name" | sha256sum --check --status
}

core=https://raw.githubusercontent.com/cnlohr/mini-rv32ima/84858f58cb41899705e2ff2d6ee3b2d5c0795bfe/mini-rv32ima
images=https://raw.githubusercontent.com/cnlohr/mini-rv32ima-images/7da8c6e486b7d510426b5c2283cd338abcf04eb7/images
get mini-rv32ima.h 049b916d9ad628fbe9f67fd3401412c0100b0369efc93acdf81c0c0d51293dc1 "$core/mini-rv32ima.h"
get default64mbdtc.h 1ba7a0af834dfbd4e5c24260e33f05779feea897b8f963c84ac4c81a0ea03745 "$core/default64mbdtc.h"
get linux.zip add651195348b538c309becb39c5f8ef4f9d15ec275a2954b02016fc38091393 "$images/linux-6.1.14-rv32nommu-cnl-1.zip"
python3 - "$work" <<'PY'
import pathlib, sys, zipfile
root = pathlib.Path(sys.argv[1])
with zipfile.ZipFile(root / "linux.zip") as z:
    if z.getinfo("Image").file_size != 3476752:
        raise ValueError("unexpected Linux kernel size")
    (root / "Image").write_bytes(z.read("Image"))
PY
printf '%s  %s\n' 5f596134705d5aa8e7c8c406695a560d08faaff4a86bc715659e53cbebba6c7e "$work/Image" | sha256sum --check --status

if [[ -n ${WASI_SDK_PATH:-} ]]; then
    cc=("$WASI_SDK_PATH/bin/clang" --target=wasm32-unknown-unknown)
elif [[ -n ${ZIG:-} ]]; then
    cc=("$ZIG" cc -target wasm32-freestanding)
else
    cc=(clang --target=wasm32-unknown-unknown)
fi
"${cc[@]}" -nostdlib -ffreestanding -O2 -fwrapv -fno-strict-aliasing -fno-builtin \
    -Wl,--no-entry -Wl,--export=ram -Wl,--export=serial -Wl,--export=output_size \
    -Wl,--export=send_command -Wl,--export=boot -Wl,--export=step -Wl,--export-memory \
    -Wl,--strip-all -I"$work" scripts/workloads/rv32.c -o "$work/rv32.wasm"
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --bin igata
fi
"${IGATA_BIN:-target/debug/igata}" compile "$work/rv32.wasm" -o "$work/guest"
mkdir -p "$work/guest/tests"
cp scripts/workloads/rv32.rs "$work/guest/tests/linux.rs"
IGATA_KERNEL="$work/Image" cargo test --offline --release -j1 \
    --manifest-path "$work/guest/Cargo.toml" --test linux -- --nocapture
