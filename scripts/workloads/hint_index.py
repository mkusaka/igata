"""Compare two igata compilers on exact code hints and near misses."""

import argparse
import os
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

DRIVER = """
use igata_guest::{Instance, Limits};
use std::{hint::black_box, time::Instant};

fn main() {
    for mode in [0, 1, 2] {
        let mut g = Instance::new((), Limits::default()).unwrap();
        g.rt.limits.fuel = u64::MAX;
        let n = WIDTH;
        g.rt.limits.max_stack_values = (12000 * (n + 2)).max(g.rt.limits.max_stack_values);
        let init = |m: &mut [u8]| {
            m[1..n-6].fill(1);
            m[n-6..n].copy_from_slice(&[32,0,65,0,106,11]);
        };
        let shared = g.rt.shared_memory(0);
        if let Some(mem) = &shared {
            mem.with_bytes(|m| init(m));
        } else {
            init(&mut g.rt.memory);
        }
        let start = Instant::now();
        for i in 0..12000 {
            let byte = match mode {
                0 => 0,
                1 => ((i*17+7)%64) as u8,
                _ => 127,
            };
            if let Some(mem) = &shared {
                mem.with_bytes(|m| m[n-3] = byte);
            } else {
                g.rt.memory[n-3] = byte;
            }
            let expected = if byte == 127 { 41 } else { 42 + i32::from(byte) };
            assert_eq!(g.export_run(black_box(n) as i32, 42), Ok(expected));
        }
        println!("{}", start.elapsed().as_micros());
    }
}
"""


def guest(width, shared):
    memory = "(memory 1 1 shared)" if shared else "(memory 1)"
    fields = [
        f"(module (type $t (func (param i32) (result i32))) {memory} (env $e)",
        '(func (export "run") (param i32 i32) (result i32)',
        "local.get 1 i32.const 0 local.get 0 func.new 0 $t $e call_ref $t)",
    ]
    for index in reversed(range(64)):
        body = [0] + [1] * (width - 7) + [32, 0, 65, index, 106, 11]
        literal = "".join(f"\\{b:02x}" for b in body)
        fields.append(f'(data $code_{index} "{literal}")')
    return "\n".join(fields) + ")"


def compare(root, compilers, width, repeat, shared):
    source = root / "guest.wat"
    source.write_text(guest(width, shared))
    samples = [[], []]
    artifacts = []
    for pair in range(repeat):
        for index in [pair % 2, 1 - pair % 2]:
            out = root / f"guest-{width}-{pair}-{index}"
            start = time.monotonic_ns()
            subprocess.run(
                [compilers[index], "compile", source, "-o", out],
                check=True,
                stdout=subprocess.DEVNULL,
            )
            samples[index].append((time.monotonic_ns() - start) // 1000)
    for index in range(2):
        out = root / f"guest-{width}-0-{index}"
        size = sum(p.stat().st_size for p in (out / "src").rglob("*.rs"))
        print(f"width={width} version={index} source_bytes={size} "
              f"compile_us={statistics.median(samples[index])}", flush=True)
        (out / "src/main.rs").write_text(DRIVER.replace("WIDTH", str(width)))
        cargo = os.getenv("CARGO", "cargo")
        subprocess.run(
            [cargo, "build", "--quiet", "--release", "--offline", "--target-dir", "target"],
            cwd=out,
            check=True,
        )
        artifacts.append(out / "target/release/igata-guest")
    timings = [[], []]
    for pair in range(repeat):
        for index in [pair % 2, 1 - pair % 2]:
            result = subprocess.check_output([artifacts[index]], text=True)
            timings[index].append(tuple(map(int, result.split())))
    for index in range(2):
        medians = tuple(map(statistics.median, zip(*timings[index])))
        print(f"width={width} version={index} fixed_rotating_miss_us={medians}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--repeat", type=int, default=7)
    parser.add_argument("--width", type=int, nargs="+", default=[7, 39])
    parser.add_argument("--shared", action="store_true", help="match under the code memory lock")
    args = parser.parse_args()
    if args.repeat < 1 or any(w < 7 or w > 4096 for w in args.width):
        parser.error("require a positive repeat count and widths between 7 and 4096")
    with tempfile.TemporaryDirectory() as tmp:
        for width in args.width:
            compilers = [args.before.resolve(), args.after.resolve()]
            compare(Path(tmp), compilers, width, args.repeat, args.shared)
