#!/usr/bin/env bash
# JSON Lines on stdout, diagnostics on stderr. The base mode uses only the standard library.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_NET_OFFLINE=true
export CARGO_INCREMENTAL=0
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"
if [[ -z "${IGATA_BIN:-}" ]]; then
    cargo build --quiet --locked --offline --release --bin igata
    export IGATA_BIN="${CARGO_TARGET_DIR:-target}/release/igata"
fi
python3 -B - "$@" <<'PY'
import hashlib
import json
import os
from pathlib import Path
import platform
from statistics import median_low
import subprocess
import sys
import tempfile
import time

compare = os.environ.get("IGATA_COMPARE") == "1"
guided = os.environ.get("IGATA_PGO") == "1"
aot = os.environ.get("IGATA_WASM2C") == "1"
binary_input = os.environ.get("IGATA_BINARY_INPUT") == "1"
init_samples = os.environ.get("IGATA_INIT_SAMPLES")
if init_samples is not None:
    try:
        init_samples = int(init_samples)
    except ValueError:
        sys.exit("expected IGATA_INIT_SAMPLES in 1..1001")
    if not 1 <= init_samples <= 1001:
        sys.exit("expected IGATA_INIT_SAMPLES in 1..1001")
    if compare or guided or aot:
        sys.exit("initialization sampling is separate from comparison, wasm2c and PGO modes")
if compare or guided or aot or binary_input:
    sys.path.insert(0, str(Path("scripts").resolve()))
if compare:
    import compare as external
if guided:
    import pgo
if aot or binary_input:
    import wasm2c_bench

profiles = sys.argv[1:] or ["balanced", "speed", "size", "fast-build"]
if not set(profiles) <= {"balanced", "speed", "size", "fast-build"}:
    sys.exit("expected balanced, speed, size or fast-build")
split_crates = int(os.environ.get("IGATA_SPLIT_CRATES", "0"))
if not (0 <= split_crates <= 256):
    sys.exit("expected 0..256 split crates")
samples = int(os.environ.get("IGATA_SAMPLES", "101"))
n = int(os.environ.get("IGATA_ITERATIONS", "50000"))
if not (1 <= samples <= 10001 and 1 <= n <= 10000000):
    sys.exit("expected 1..10001 samples of 1..10000000 iterations")
tool = Path(os.environ["IGATA_BIN"]).resolve(strict=True)
rust = subprocess.check_output(["rustc", "--version"], text=True).strip()
cargo = subprocess.check_output(["cargo", "--version"], text=True).strip()

def measure(command, input_bytes=None, *, stdout=subprocess.DEVNULL):
    start = time.monotonic_ns()
    with subprocess.Popen(command, stdout=stdout) as child:
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
    if child.returncode:
        sys.exit("benchmark subprocess failed")
    peak_kib = usage.ru_maxrss // (1024 if sys.platform == "darwin" else 1)
    elapsed = time.monotonic_ns() - start
    result = {"ms": round(elapsed / 1e6, 3), "peak_kib": peak_kib}
    if input_bytes is not None:
        result["wasm_mb_per_s"] = round(input_bytes * 1000 / elapsed, 6)
        result["peak_rss_per_wasm_byte"] = round(peak_kib * 1024 / input_bytes, 3)
    return result

def generated_state(root):
    return {
        path.relative_to(root).as_posix(): (
            path.stat().st_mtime_ns,
            hashlib.sha256(path.read_bytes()).digest(),
        )
        for path in root.rglob("*") if path.is_file()
    }

# Share the original mix kernel with the single-case throughput test.
wat = Path("tests/fixtures/mix.wat").read_text().rstrip()
assert wat.endswith(")")
wat = wat[:-1] + """
  (memory 1)
  (func (export "ring") (param $seed i32) (param $n i32) (result i32)
    (loop $again
      local.get $n i32.const 4095 i32.and i32.const 2 i32.shl
      local.get $seed i32.store
      local.get $seed i32.const 4095 i32.and i32.const 2 i32.shl
      i32.load local.get $n i32.add i32.const 5 i32.rotl local.set $seed
      local.get $n i32.const 1 i32.sub local.tee $n br_if $again)
    local.get $seed)
  (func $piece (param i32 i32) (result i32)
    local.get 0 local.get 1 i32.xor i32.const 13 i32.rotl)
  (func (export "calls") (param $seed i32) (param $n i32) (result i32)
    (loop $again
      local.get $seed local.get $n call $piece local.set $seed
      local.get $n i32.const 1 i32.sub local.tee $n br_if $again)
    local.get $seed))
"""

if aot:
    wat = wat.replace("(memory 1)", '(memory (export "memory") 1)')

runner = r"""
#![forbid(unsafe_code)]
use igata_guest::{Instance, Limits};
use std::{hint::black_box, time::Instant};

const N: u32 = @N@;
const SAMPLES: usize = @S@;
fn timed(f: impl FnOnce()->u32) -> (u32, u128) {
    let start = Instant::now();
    let result = black_box(f());
    (result, start.elapsed().as_nanos())
}
fn main() {
    let mode = std::env::args().nth(1);
    let initialize = || {
        let start = Instant::now();
        let limits = Limits { fuel: u64::MAX, ..Limits::default() };
        let guest = Instance::new((), limits);
        let elapsed = start.elapsed().as_nanos();
        (guest.unwrap(), elapsed)
    };
@INIT_SERIES@    let seed_offset = if mode.as_deref() == Some("train") {0x80000000} else {0};
    let (mut guest, elapsed) = initialize();
    println!("init {elapsed}");
    if mode.as_deref() == Some("init-only") {
        black_box(&guest);
        return;
    }
    let mut ring = vec![0u32;4096];
    for name in ["mix", "ring", "calls"] {
        for sample in 0..SAMPLES+3 {
            let seed = black_box((sample as u32).wrapping_mul(2654435761) ^ seed_offset);
            let n = black_box(N);
            let mut reference = || {
                let mut s = seed;
                match name {
                    "mix" => for i in (1..=n).rev() {
                        s=(s.rotate_left(7)^i).wrapping_mul(16777619);
                    },
                    "ring" => for i in (1..=n).rev() {
                        ring[(i&4095) as usize]=s;
                        s=ring[(s&4095) as usize].wrapping_add(i).rotate_left(5);
                    },
                    _ => for i in (1..=n).rev() {s=(s^i).rotate_left(13);}
                }
                s
            };
            let fuel_before = guest.rt.limits.fuel;
            let mut generated = || match name {
                "mix"=>guest.export_mix(seed as i32,n as i32).unwrap() as u32,
                "ring"=>guest.export_ring(seed as i32,n as i32).unwrap() as u32,
                _=>guest.export_calls(seed as i32,n as i32).unwrap() as u32,
            };
            let (native,translated) = if sample%2==0 {
                (timed(&mut reference),timed(&mut generated))
            } else {
                let g=timed(&mut generated);
                (timed(&mut reference),g)
            };
            assert_eq!(native.0,translated.0,"{name} sample {sample}");
            let fuel_used = fuel_before.checked_sub(guest.rt.limits.fuel).expect("guest fuel increased");
            println!("{name} {} {} {} {fuel_used}",native.1,translated.1,native.0);
        }
    }
@DUMP@    for (i,word) in ring.iter().enumerate() {
        assert_eq!(&guest.rt.memory[4*i..4*i+4],&word.to_le_bytes());
    }
}
""".replace("@N@", str(n)).replace("@S@", str(samples))

runner = runner.replace("@DUMP@", r"""    if std::env::args().nth(1).as_deref() == Some("dump") {
        std::fs::write(std::env::args().nth(2).unwrap(),&guest.rt.memory[..16384]).unwrap();
    }
""" if aot else "")

INIT_WARMUPS = 3
runner = runner.replace("@INIT_SERIES@", r"""    if mode.as_deref() == Some("init-series") {
        let mut timings = [0; @INIT_COUNT@];
        for elapsed in &mut timings {
            let (guest, duration) = initialize();
            drop(black_box(guest));
            *elapsed = duration;
        }
        for elapsed in timings {
            println!("init {elapsed}");
        }
        return;
    }
""".replace("@INIT_COUNT@", str(init_samples + INIT_WARMUPS)) if init_samples else "")

def parse_init(output, expected, label):
    lines = output.splitlines(keepends=True)
    if len(lines) != expected or any(
        not (line.startswith(b"init ") and line.endswith(b"\n") and line[5:-1].isdigit())
        for line in lines
    ):
        sys.exit(f"expected {expected} initialization measurement(s) from {label}")
    return [int(line[5:-1]) for line in lines]

def percentiles(values):
    ordered = sorted(values)
    return {f"p{pct}": ordered[(len(ordered)*pct-1)//100] for pct in (50, 95, 99)}

def distribution(values):
    return {name: round(value / n, 4) for name, value in percentiles(values).items()}

# These kernels each execute the Loop, its final End, the result's
# local.get and the function End once. The calls loop also charges the
# six instructions in $piece, including its End, on each iteration.
fuel_per_sample = {case: 4 + n * cost for case, cost in {
    "mix": 13, "ring": 23, "calls": 15,
}.items()}
for profile in profiles:
    with tempfile.TemporaryDirectory(prefix="igata-perf-") as td:
        root = Path(td)
        if compare:
            source = external.binary(root, wat)
        elif aot or binary_input:
            source = wasm2c_bench.binary(root, wat)
        else:
            source = root / "input.wat"
            source.write_text(wat)
        out = root / "guest"
        stats = dict(profile=profile, samples=samples, iterations=n,
                     arch=platform.machine(), os=platform.system(), rust=rust, cargo=cargo,
                     input_wat_bytes=len(wat.encode()))
        command = [tool, "compile", source, "-o", out, "--profile", profile]
        if split_crates:
            command.extend(["--split-crates", str(split_crates)])
            stats["split_crates"] = split_crates
        wasm_bytes = None
        if source.suffix == ".wasm":
            data = source.read_bytes()
            if not data.startswith(b"\0asm\x01\0\0\0"):
                sys.exit("expected a core Wasm binary")
            wasm_bytes = len(data)
            stats["input_wasm_bytes"] = wasm_bytes
            stats["input_wasm_sha256"] = hashlib.sha256(data).hexdigest()
        stats["generate"] = measure(command, wasm_bytes)
        before = generated_state(out)
        stats["regenerate"] = measure(command, wasm_bytes)
        after = generated_state(out)
        changed = sorted(name for name in before.keys() | after.keys()
                         if before.get(name) != after.get(name))
        if changed:
            sys.exit(f"regeneration changed generated artifacts or timestamps: {', '.join(changed)}")
        emitted = sorted(out.rglob("*.rs"))
        stats["generated_rs_bytes"] = sum(f.stat().st_size for f in emitted)
        if wasm_bytes is not None:
            stats["rust_bytes_per_wasm_byte"] = round(stats["generated_rs_bytes"] / wasm_bytes, 3)
        digest = hashlib.sha256()
        for f in emitted:
            digest.update(f.relative_to(out).as_posix().encode() + b"\0")
            digest.update(f.read_bytes())
        stats["generated_rs_sha256"] = digest.hexdigest()
        (out / "src/main.rs").write_text(runner)
        target = root / "target"
        build = ["cargo", "build", "--release", "--quiet", "--offline",
                 "--manifest-path", out / "Cargo.toml", "--target-dir", target]
        stats["build"] = measure(build)
        stats["unchanged_build"] = measure(build)
        binary = target / "release/igata-guest"
        stats["binary_bytes"] = binary.stat().st_size
        with tempfile.TemporaryFile() as startup:
            launch = measure([binary, "init-only"], stdout=startup)
            startup.seek(0)
            launch["init_ns"], = parse_init(startup.read(), 1, "first launch")
            stats["first_launch"] = launch
        if init_samples is not None:
            del stats["samples"], stats["iterations"]
            first = [launch["init_ns"]]
            for _ in range(init_samples - 1):
                first.extend(parse_init(subprocess.check_output([binary, "init-only"]), 1,
                                        "fresh process"))
            warm = parse_init(subprocess.check_output([binary, "init-series"]),
                              init_samples + INIT_WARMUPS, "warm process")
            stats["initialization"] = {
                "samples_per_series": init_samples,
                "warm_process_warmups": INIT_WARMUPS,
                "fresh_process_instance_ns": percentiles(first),
                "warm_process_instance_ns": percentiles(warm[INIT_WARMUPS:]),
            }
            print(json.dumps(stats, sort_keys=True), flush=True)
            continue
        dump = ["dump", root / "igata.ring"] if aot else []
        result = subprocess.check_output([binary, *dump], text=True).splitlines()
        stats["init_ns"] = int(result[0].split()[1])
        stats["ns_per_iteration"] = {}
        expected = {}
        igata_p50_ns = {}
        for case in ("mix", "ring", "calls"):
            rows = [line.split() for line in result[1:] if line.startswith(case+" ")]
            if len(rows) != samples+3:
                sys.exit("incomplete timing series")
            expected[case] = [int(row[3]) for row in rows]
            costs = {int(row[4]) for row in rows}
            expected_fuel = fuel_per_sample[case]
            if costs != {expected_fuel}:
                sys.exit(f"{profile} {case} expected {expected_fuel} fuel per sample, got {sorted(costs)}")
            rows = rows[3:]
            reference_elapsed = [int(row[1]) for row in rows]
            generated_elapsed = [int(row[2]) for row in rows]
            reference_median = median_low(reference_elapsed)
            generated_median = median_low(generated_elapsed)
            if compare:
                igata_p50_ns[case] = generated_median
            stats["ns_per_iteration"][case] = dict(
                native=distribution(reference_elapsed), generated=distribution(generated_elapsed),
                median_ratio=round(generated_median/reference_median, 3) if reference_median else None)
        stats["fuel_per_sample"] = fuel_per_sample
        if guided:
            optimized, report = pgo.train(out / "Cargo.toml", root / "pgo", ["train"])
            lines = subprocess.check_output([optimized], text=True).splitlines()
            report["init_ns"] = int(lines[0].split()[1])
            report["ns_per_iteration"] = {}
            for case, values in expected.items():
                rows = [line.split() for line in lines[1:] if line.startswith(case+" ")]
                if [int(r[3]) for r in rows] != values:
                    raise ValueError(f"PGO output disagrees on {case}")
                if {int(r[4]) for r in rows} != {fuel_per_sample[case]}:
                    raise ValueError(f"PGO fuel consumption disagrees on {case}")
                report["ns_per_iteration"][case] = distribution([int(r[2]) for r in rows[3:]])
            stats["pgo"] = report
        if compare:
            timings, native_build, ratios = external.compare(
                source, n, samples, expected, igata_p50_ns, distribution, measure)
            stats["external_ns_per_iteration"] = timings
            stats["native_c_build"] = native_build
            stats["external_p50_ratio"] = ratios
        if aot:
            stats["wasm2c"] = wasm2c_bench.compare(
                source, n, samples, expected, distribution, measure)
        print(json.dumps(stats, sort_keys=True), flush=True)
PY
