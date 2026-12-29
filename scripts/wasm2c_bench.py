"""Optional WABT wasm2c comparison. No dependency in the generated Rust."""

import hashlib
import os
from pathlib import Path
import platform
import shutil
import subprocess


def binary(root, wat):
    text, source = root / "input.wat", root / "input.wasm"
    text.write_text(wat)
    subprocess.run(["wat2wasm", text, "-o", source], check=True)
    return source


def compare(source, iterations, samples, expected, distribution, measure):
    tool = shutil.which("wasm2c")
    if not tool:
        raise RuntimeError("install WABT with wasm2c or add it to PATH")
    prefix = Path(tool).resolve().parent.parent
    runtime = Path(os.environ.get("WASM2C_RUNTIME", prefix / "src/wasm2c"))
    sources = [runtime / n for n in ("wasm-rt-impl.c", "wasm-rt-mem-impl.c")]
    if not all(p.is_file() for p in [*sources, runtime / "wasm-rt.h"]):
        raise ValueError("point WASM2C_RUNTIME at the WABT wasm2c runtime sources")
    cc = os.environ.get("CC", "cc")
    root = source.parent
    guest, exe = root / "perf.c", root / "wasm2c-run"
    info = {
        "version": subprocess.check_output([tool, "--version"], text=True).strip(),
        "c_compiler": subprocess.check_output([cc, "--version"], text=True).splitlines()[0],
        "input_wasm_bytes": source.stat().st_size,
        "input_wasm_sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
        "generate": measure([tool, "-n", "perf", source, "-o", guest]),
        "generated_c_bytes": guest.stat().st_size + guest.with_suffix(".h").stat().st_size,
    }
    command = [
        cc, "-std=gnu11", "-O3", "-DWASM_RT_MEMCHECK_BOUNDS_CHECK=1",
        "-DWASM_RT_STACK_DEPTH_COUNT=1", "-I", runtime, "-I", root,
        "scripts/wasm2c-bench.c", guest, *sources, "-lm", "-o", exe,
    ]
    if platform.system() == "Linux":
        command.append("-fuse-ld=mold")
    info["build"] = measure(command)
    info["binary_bytes"] = exe.stat().st_size
    total = samples + 3
    ring = root / "wasm2c.ring"
    output = subprocess.check_output(
        [exe, str(iterations), str(total), ring], text=True
    ).splitlines()
    if len(output) != 1 + total * len(expected):
        raise ValueError("incomplete wasm2c timing series")
    info["init_ns"] = int(output[0].split()[1])
    info["ns_per_iteration"] = {}
    for case, results in expected.items():
        rows = [line.split() for line in output if line.startswith(case + " ")]
        if [int(row[1]) for row in rows] != results:
            raise ValueError(f"wasm2c disagrees on {case}")
        info["ns_per_iteration"][case] = distribution([int(row[2]) for row in rows[3:]])
    if ring.read_bytes() != (root / "igata.ring").read_bytes():
        raise ValueError("wasm2c final memory disagrees")
    info["ring_sha256"] = hashlib.sha256(ring.read_bytes()).hexdigest()
    return info
