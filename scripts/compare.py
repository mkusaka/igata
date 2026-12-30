"""Optional controlled comparison for perf.sh. Called from the repository root."""

import hashlib
from importlib.metadata import version
import os
from pathlib import Path
import subprocess
import time

import wasmtime


CASES = ("mix", "ring", "calls")
WARMUPS = 3


def binary(root, wat):
    source = root / "input.wasm"
    source.write_bytes(wasmtime.wat2wasm(wat))
    return source


def compare(source, iterations, samples, results, distribution, measure):
    """Measure the same seeds and loop trip counts, then check every return value."""
    cc = os.environ.get("CC", "cc")
    c_runner = source.parent / "native"
    build = measure([cc, "-std=c11", "-O3", "scripts/compare.c", "-o", c_runner])
    build["executable_bytes"] = c_runner.stat().st_size
    node_version = subprocess.check_output(
        ["node", "-p", "process.versions.v8"], text=True
    ).strip()
    report = {
        "c": subprocess.check_output([cc, "--version"], text=True).splitlines()[0],
        "v8": node_version,
        "wasmtime": version("wasmtime"),
        "input_wasm_sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
        "input_wasm_bytes": source.stat().st_size,
    }
    total = samples + WARMUPS
    args = [str(iterations), str(total)]
    c = subprocess.check_output([c_runner, *args], text=True).splitlines()
    js = subprocess.check_output(
        ["node", "scripts/compare.cjs", source, *args], text=True
    ).splitlines()
    engine = wasmtime.Engine()
    module = wasmtime.Module(engine, source.read_bytes())
    store = wasmtime.Store(engine)
    exports = wasmtime.Instance(store, module, []).exports(store)
    if len(c) != total * len(CASES) or len(js) != len(c):
        raise ValueError("incomplete external timing series")

    for index, case in enumerate(CASES):
        fn = exports[case]
        readings = {"c": [], "v8": [], "wasmtime": []}
        for i in range(total):
            seed = (i * 2654435761) & 0xFFFFFFFF
            before = time.perf_counter_ns()
            value = fn(store, seed, iterations)
            elapsed = time.perf_counter_ns() - before
            offset = index * total + i
            expect = results[case][i]
            if (value & 0xFFFFFFFF) != expect:
                raise ValueError(f"Wasmtime disagrees on {case} sample {i}")
            if i >= WARMUPS:
                readings["wasmtime"].append(elapsed)
            for key, row in (("c", c[offset]), ("v8", js[offset])):
                actual_case, actual, elapsed_ns = row.split()
                if actual_case != case or int(actual) != expect:
                    raise ValueError(f"{key} disagrees on {case} sample {i}")
                if i >= WARMUPS:
                    readings[key].append(int(elapsed_ns))
        report[case] = {key: distribution(data) for key, data in readings.items()}
    return report, build
