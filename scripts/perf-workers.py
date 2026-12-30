"""Exercise scheduling on clustered heavy functions, checking deterministic output."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def uint(n):
    data = bytearray()
    while n >= 128:
        data.append(128 | (n & 127))
        n >>= 7
    data.append(n)
    return bytes(data)


def sized(data):
    return uint(len(data)) + data


def section(tag, entries):
    return bytes([tag]) + sized(uint(len(entries)) + b"".join(entries))


def skewed():
    # Distinct exported bodies, largest first. The first 20 each contain
    # about 128 KiB of Wasm, the rest are about 1 KiB each.
    prefix = b"\0asm\x01\0\0\0"
    bodies, exports = [], []
    for i in range(128):
        steps = (42000 if i < 20 else 240) + i
        body = b"\0\x20\0" + b"\x41\x01\x6a" * steps + b"\x0b"
        bodies.append(sized(body))
        exports.append(sized(f"f{i}".encode()) + b"\0" + uint(i))
    return b"".join([prefix, section(1, [b"\x60\x01\x7f\x01\x7f"]),
                     section(3, [b"\0"] * len(bodies)), section(7, exports),
                     section(10, bodies)])


def run(tool, wasm, out, jobs):
    start = time.monotonic()
    with subprocess.Popen([tool, "compile", wasm, "-o", out,
                           "--jobs", str(jobs), "--split-crates", "16"]) as proc:
        _, status, usage = os.wait4(proc.pid, 0)
        proc.returncode = os.waitstatus_to_exitcode(status)
        if proc.returncode:
            raise SystemExit("generation failed")
    elapsed = time.monotonic() - start
    peak_kib = usage.ru_maxrss // (1024 if sys.platform == "darwin" else 1)
    digest = hashlib.sha256()
    total = 0
    rust_bytes = 0
    for file in sorted(out.rglob("*")):
        if file.is_file():
            data = file.read_bytes()
            digest.update(sized(file.relative_to(out).as_posix().encode()))
            digest.update(sized(data))
            total += len(data)
            if file.suffix == ".rs":
                rust_bytes += len(data)
    if not rust_bytes:
        raise SystemExit("generation emitted no Rust source")
    report = dict(jobs=jobs, seconds=round(elapsed, 3), peak_rss_kib=peak_kib,
                  bytes=total, generated_rs_bytes=rust_bytes, sha256=digest.hexdigest())
    with wasm.open("rb") as source:
        if source.read(8) == b"\0asm\x01\0\0\0":
            size = os.fstat(source.fileno()).st_size
            report.update(input_wasm_bytes=size,
                          wasm_mb_per_s=round(size / elapsed / 1e6, 6),
                          peak_rss_per_wasm_byte=round(peak_kib * 1024 / size, 3),
                          rust_bytes_per_wasm_byte=round(rust_bytes / size, 3))
    print(json.dumps(report), flush=True)
    return digest.digest()


def main():
    tool = Path(os.getenv("IGATA_BIN", "target/release/igata")).resolve(strict=True)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        if len(sys.argv) == 2:
            wasm = Path(sys.argv[1])
        else:
            wasm = root / "clustered.wasm"
            wasm.write_bytes(skewed())
        reference = run(tool, wasm, root / "single", 1)
        for i in range(3):
            if run(tool, wasm, root / f"parallel-{i}", 4) != reference:
                raise SystemExit("parallel output differs")


if __name__ == "__main__":
    main()
