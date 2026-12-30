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
    if [[ $variant == train ]]; then
        "$tool" compile "$module" -o "$out" --split-crates 12 --split 20 --jobs 1 --profile-funcs
        cp scripts/workloads/lua_profile.rs "$out/src/main.rs"
        IGATA_TRAIN="$work/counts" cargo run --quiet --offline -j1 --manifest-path "$out/Cargo.toml" \
            --target-dir "$out/target"
        continue
    fi
    python3 - "$module" "$out" "$tool" "$variant" "$work/counts" <<'PY'
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import time

module, out, tool, variant, counts = sys.argv[1:]
module, out = Path(module), Path(out)
wasm_bytes = module.stat().st_size
digest = hashlib.sha256()
with module.open("rb") as source:
    header = source.read(8)
    if header != b"\0asm\x01\0\0\0":
        sys.exit("expected a core Wasm binary")
    digest.update(header)
    for block in iter(lambda: source.read(1 << 20), b""):
        digest.update(block)

def measure(command):
    start = time.monotonic_ns()
    with subprocess.Popen(command) as child:
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
    if child.returncode:
        raise SystemExit(f"benchmark subprocess failed: {command[0]}")
    elapsed = time.monotonic_ns() - start
    peak_kib = usage.ru_maxrss // (1024 if sys.platform == "darwin" else 1)
    return elapsed, {"ms": round(elapsed / 1e6, 3), "peak_kib": peak_kib}

elapsed, generation = measure([
    tool, "compile", module, "-o", out, "--split-crates", "12", "--split", "20",
    "--jobs", "1", "--hot-funcs", counts,
])
generation["wasm_mb_per_s"] = round(wasm_bytes * 1000 / elapsed, 6)
generation["peak_rss_per_wasm_byte"] = round(generation["peak_kib"] * 1024 / wasm_bytes, 3)
rust_bytes = sum(path.stat().st_size for path in out.rglob("*.rs"))
src = out / "src"
groups = sorted(src.glob("group*.rs"))
group_bytes = [
    sum((src / part).stat().st_size
        for part in re.findall(r'include!\("(part\d+\.rs)"\);', group.read_text()))
    for group in groups
]
manifest = out / "Cargo.toml"
metadata = manifest.read_text()
override = "[profile.release.package."
cold = sum(line.startswith(override) for line in metadata.splitlines())
if not cold:
    sys.exit("expected a cold package in the profiled Lua workload")
print(f"{variant} ({cold} cold packages)", flush=True)
if variant == "uniform":
    # The variants keep the same layout and cold attributes.
    manifest.write_text(metadata.split(override, 1)[0])
shutil.copyfile("scripts/workloads/lua_profile.rs", src / "main.rs")
target = out / "target"
_, build = measure(["cargo", "build", "--quiet", "--offline", "-j1", "--release",
                    "--manifest-path", manifest, "--target-dir", target])
exe = target / "release/igata-guest"
print(f"Fresh build {build['ms'] / 1000:.2f} s, executable {exe.stat().st_size} bytes", flush=True)
# A release run must emit one timing row after all correctness checks.
runtime = subprocess.check_output([exe])
matching = re.fullmatch(rb"lua_runtime ([0-9]+) (3) (101) ([0-9]+) ([0-9]+) ([0-9]+)\n",
                        runtime)
if not matching:
    sys.exit("expected one complete Lua runtime timing row")
init_ns, warmups, samples, p50, p95, p99 = map(int, matching.groups())
if not p50 <= p95 <= p99:
    sys.exit("expected monotone Lua invocation percentiles")
print(json.dumps({
    "variant": variant,
    "arch": platform.machine(),
    "os": platform.system(),
    "rust": subprocess.check_output(["rustc", "--version"], text=True).strip(),
    "cargo": subprocess.check_output(["cargo", "--version"], text=True).strip(),
    "input_wasm_bytes": wasm_bytes,
    "input_wasm_sha256": digest.hexdigest(),
    "generated_rs_bytes": rust_bytes,
    "rust_bytes_per_wasm_byte": round(rust_bytes / wasm_bytes, 3),
    "code_groups": len(groups),
    "largest_group_body_bytes": max(group_bytes, default=0),
    "generate": generation,
    "build": build,
    "binary_bytes": exe.stat().st_size,
    "runtime": {
        "first_instance_init_ns": init_ns,
        "warmups": warmups,
        "samples": samples,
        "invocation_ns": {"p50": p50, "p95": p95, "p99": p99},
    },
}, sort_keys=True), flush=True)
PY
done
