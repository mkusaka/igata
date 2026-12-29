#!/usr/bin/env bash
# Measure balanced release builds with and without package-level cold optimization.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
module=${1:?supply the Lua WASI command built by scripts/lua-suite.sh}
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --offline --bin igata -j1
fi
tool=${IGATA_BIN:-target/debug/igata}
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
for variant in train uniform guided; do
    out="$work/$variant"
    args=()
    if [[ $variant == train ]]; then
        args=(--profile-funcs)
    else
        args=(--hot-funcs "$work/counts")
    fi
    "$tool" compile "$module" -o "$out" --split-crates 12 --split 20 --jobs 1 "${args[@]}"
    cp scripts/workloads/lua_profile.rs "$out/src/main.rs"
    if [[ $variant == train ]]; then
        IGATA_TRAIN="$work/counts" cargo run --quiet --offline -j1 --manifest-path "$out/Cargo.toml"
        continue
    fi
    cold=$(grep -c '^\[profile.release.package' "$out/Cargo.toml")
    if [[ $variant == uniform ]]; then
        # Keep the layout and cold attributes identical between builds.
        sed -i '/^\[profile.release.package/,$d' "$out/Cargo.toml"
    fi
    printf '%s (%d cold packages)\n' "$variant" "$cold"
    python3 - "$out" <<'PY'
from pathlib import Path
import subprocess, sys, time
out = Path(sys.argv[1])
start = time.monotonic()
subprocess.run(["cargo", "build", "--quiet", "--offline", "-j1", "--release", "--manifest-path", str(out / "Cargo.toml")], check=True)
exe = out / "target/release/igata-guest"
print(f"Fresh build {time.monotonic() - start:.2f} s, executable {exe.stat().st_size} bytes", flush=True)
subprocess.run([str(exe)], check=True)
PY
done
