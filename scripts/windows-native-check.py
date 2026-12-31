"""Actual native Windows Rust integration tests with strict machine/test inventory."""
from __future__ import annotations

import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import struct
import subprocess
import sys

PIN = "1.101.0"
RUST_COMMIT = "4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25"
TARGETS = {
    "x86_64-pc-windows-msvc": ("X64", "x64", "x86_64", 0x8664,
        "247e9693d316da9857e44990e5e11709f596f18112251b8026ec6eed80bdf38a"),
    "aarch64-pc-windows-msvc": ("ARM64", "arm64", "aarch64", 0xAA64,
        "c2eaa48231229b966bfef21554df203221862a9fc94ec2a6908aad5eaa6c0ba0"),
}
NODE = "v22.23.5"
TEST_TARGETS = {"igata", "simd", "flex", "table_callbacks", "snapshot"}
CASE_FILES = ("simd", "flex", "table_callbacks", "snapshot")
EXPECTED_CASE_COUNTS = {"simd": 3, "flex": 5, "table_callbacks": 1, "snapshot": 12}
RESULT = re.compile(r"^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out; finished in [0-9.]+s$", re.M)
CASE = re.compile(r"^test (\S+) \.\.\. ok$", re.M)
LIST = re.compile(r"^(\S+): test$", re.M)


def sha(path: Path) -> str:
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def pe_machine(path: Path) -> int:
    with path.open("rb") as f:
        hdr = f.read(64)
        if len(hdr) != 64 or hdr[:2] != b"MZ":
            raise ValueError("not a PE executable")
        offset = struct.unpack_from("<I", hdr, 60)[0]
        if not 64 <= offset <= path.stat().st_size - 24:
            raise ValueError("invalid PE header bounds")
        f.seek(offset)
        hdr = f.read(24)
        if len(hdr) != 24 or hdr[:4] != b"PE\x00\x00":
            raise ValueError("invalid PE signature")
        machine, count = struct.unpack_from("<HH", hdr, 4)
        characteristics = struct.unpack_from("<H", hdr, 22)[0]
        if not count or not characteristics & 2:
            raise ValueError("PE has no executable code")
        return machine


def inventory(listing: str, actual: str) -> list[str]:
    expected = LIST.findall(listing)
    observed = CASE.findall(actual)
    parsed = RESULT.findall(actual)
    if (not expected or len(expected) != len(set(expected))
            or collections.Counter(expected) != collections.Counter(observed)
            or len(parsed) != 1 or tuple(map(int, parsed[0])) != (len(expected), 0, 0, 0, 0)):
        raise ValueError("actual test result/complete listing mismatch")
    return sorted(observed)


def build_artifacts(log: str, root: Path, machine: int) -> tuple[dict[str, Path], Path]:
    tests = {}
    compiler = None
    for line in log.splitlines():
        event = json.loads(line)
        if event.get("reason") != "compiler-artifact" or not event.get("executable"):
            continue
        kind, name = event["target"]["kind"], event["target"]["name"]
        if name not in TEST_TARGETS:
            continue
        path = Path(event["executable"]).resolve(strict=True)
        if not path.is_relative_to(root.resolve()) or not path.is_file() or pe_machine(path) != machine:
            raise ValueError("artifact is outside target or wrong machine type")
        if event["profile"]["test"]:
            if name in tests or not ("lib" in kind or "test" in kind):
                raise ValueError("duplicate/unexpected test artifact")
            tests[name] = path
        elif name == "igata" and kind == ["bin"]:
            if compiler is not None:
                raise ValueError("duplicate compiler artifact")
            compiler = path
    if set(tests) != TEST_TARGETS or compiler is None:
        raise ValueError("missing required actual native test/compiler executable")
    return tests, compiler


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--target", choices=tuple(TARGETS), required=True)
    p.add_argument("--node", type=Path, required=True)
    p.add_argument("--output", type=Path, required=True)
    args = p.parse_args()
    root = Path(__file__).resolve().parents[1]
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    arch, node_arch, rust_arch, machine, node_sha = TARGETS[args.target]
    logs = {}

    def command(label, cmd, timeout=1200):
        process = subprocess.run([str(s) for s in cmd], cwd=root,
                                 capture_output=True, timeout=timeout)
        stdout = out / (label + ".stdout.log")
        stderr = out / (label + ".stderr.log")
        stdout.write_bytes(process.stdout)
        stderr.write_bytes(process.stderr)
        logs[label] = {"exit": process.returncode, "stdout_sha256": sha(stdout), "stderr_sha256": sha(stderr)}
        if process.returncode:
            print(f"{label}: exit {process.returncode}", flush=True)
            print(process.stderr.decode("utf-8", "replace")[-3000:], flush=True)
            raise RuntimeError(label + " failed")
        return process.stdout.decode("utf-8", "strict").replace("\r\n", "\n")

    receipt = {"status": "not_verified", "target": args.target, "test_cases": {}, "logs": logs}
    try:
        if platform.system() != "Windows" or os.environ.get("RUNNER_ARCH") != arch:
            raise ValueError("runner is not selected native Windows architecture")
        if os.environ.get("NATIVE_OS_ARCH", "").upper() != arch:
            raise ValueError("Windows OS native architecture mismatch")
        if os.environ.get("RUSTUP_TOOLCHAIN") != f"{PIN}-{args.target}" or os.environ.get("CARGO_BUILD_TARGET") != args.target:
            raise ValueError("unfixed native Rust/Cargo toolchain")
        if os.environ.get("CARGO_NET_OFFLINE") != "true":
            raise ValueError("test runs must be offline")
        rust = command("rustc", ["rustc", "-Vv"])
        cfg = command("rust-config", ["rustc", "--print", "cfg", "--target", args.target])
        cargo = command("cargo", ["cargo", "-V"])
        if (f"host: {args.target}\n" not in rust or f"commit-hash: {RUST_COMMIT}\n" not in rust
                or "release: 1.101.0\n" not in rust or f'target_arch="{rust_arch}"\n' not in cfg
                or 'target_os="windows"\n' not in cfg or not cargo.startswith("cargo 1.101.0 ")):
            raise ValueError("native Rust identity mismatch")
        rust_path = Path(command("rustc-path", ["rustup", "which", "rustc"]).strip())
        if pe_machine(rust_path) != machine:
            raise ValueError("Rust compiler is an emulated/wrong machine executable")
        node = args.node.resolve(strict=True)
        if sha(node) != node_sha or pe_machine(node) != machine:
            raise ValueError("Node official executable digest/architecture mismatch")
        node_id = command("node", [node, "-p", "process.version+' '+process.platform+' '+process.arch"]).strip()
        if node_id != f"{NODE} win32 {node_arch}":
            raise ValueError("Node actual native identity mismatch")
        # Existing tests spawn 'node' and the pinned cargo from PATH. Confirm the
        # resolved node is exactly the previously verified executable.
        import shutil
        if Path(shutil.which("node") or "").resolve() != node:
            raise ValueError("test subprocess PATH resolves different Node")
        receipt.update({"rustc": rust, "cargo": cargo.strip(), "node": node_id,
                        "node_sha256": node_sha, "rustc_machine": machine})
        build = out / "build"
        flags = ["cargo", "test", "--locked", "--offline", "--features", "native-simd", "--lib"]
        for name in CASE_FILES:
            flags.extend(["--test", name])
        flags += ["--target", args.target, "--target-dir", build, "--no-run", "--message-format=json"]
        log = command("build", flags)
        tests, compiler = build_artifacts(log, build, machine)
        receipt["native_compiler"] = {"sha256": sha(compiler), "pe_machine": pe_machine(compiler)}
        for name in sorted(tests):
            executable = tests[name]
            digest = sha(executable)
            listing = command(name+"-list", [executable, "--list"])
            actual = command(name+"-run", [executable, "--test-threads=1"])
            cases = inventory(listing, actual)
            if name in CASE_FILES:
                src = root / "tests" / (name + ".rs")
                expected = re.findall(r"(?m)^#\[test\]\s*\nfn (\w+)\(", src.read_text())
                if len(expected) != EXPECTED_CASE_COUNTS[name] or sorted(expected) != cases:
                    raise ValueError("existing integration test source/actual names mismatch")
            if sha(executable) != digest or pe_machine(executable) != machine:
                raise ValueError("test executable identity changed during run")
            receipt["test_cases"][name] = {"passed":len(cases), "failed":0,
                "ignored":0, "filtered":0, "names":cases, "exe_sha256":digest, "pe_machine":machine}
            print(f"IGATA_NATIVE_WINDOWS {args.target} {name}: {len(cases)} passed, 0 failed, 0 ignored, 0 filtered", flush=True)
        if set(receipt["test_cases"]) != TEST_TARGETS:
            raise ValueError("incomplete actual Windows test suites")
        receipt["status"] = "verified_native_windows_selected_tests"
    finally:
        receipt["checkout"] = subprocess.check_output(["git","rev-parse","HEAD"],cwd=root,text=True).strip()
        receipt["cargo_lock_sha256"] = sha(root/"Cargo.lock")
        (out/"receipt.json").write_text(json.dumps(receipt,indent=2)+"\n",encoding="utf-8")


if __name__ == "__main__":
    main()
