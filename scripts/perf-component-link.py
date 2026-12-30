"""Measure compiler scaling on repeated direct canonical exports."""

import os
import statistics
import subprocess
import tempfile
import time
from pathlib import Path


def workload(size):
    child = """(component
  (component $child
    (core func $new (canon waitable-set.new))
    (core func $drop (canon waitable-set.drop))
    (func (export "new-set") (result u32) (canon lift (core func $new)))
    (func (export "drop-set") (param "id" u32) (canon lift (core func $drop))))
"""
    copies = "  (instance (instantiate $child))\n" * size
    return child + copies + '  (export "api" (instance 0)))\n'


def measure(size):
    times = {"baseline": [], "candidate": []}
    compilers = {"baseline": os.environ["IGATA_BASE"], "candidate": os.environ["IGATA_BIN"]}
    expected = None
    for trial in range(8):
        order = ["baseline", "candidate"]
        if trial % 2:
            order.reverse()
        for label in order:
            with tempfile.TemporaryDirectory() as scratch:
                source = Path(scratch, "child.wat")
                source.write_text(workload(size), encoding="utf-8")
                output = Path(scratch, "guest")
                command = [compilers[label], "compile", source, "--profile", "speed", "-o", output]
                start = time.perf_counter_ns()
                subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
                elapsed = time.perf_counter_ns() - start
                files = {p.relative_to(output): p.read_bytes() for p in output.rglob("*.rs")}
                if not files or (expected is not None and expected != files):
                    raise RuntimeError(f"generated Rust mismatch for {size} children")
                expected = files
                if trial:
                    times[label].append(elapsed)
    for label, samples in times.items():
        print(f"{label} children={size} median_ns={statistics.median(samples)}")


if __name__ == "__main__":
    for size in (64, 512, 2048):
        measure(size)
