"""Train and rebuild a generated Cargo executable using rustc's LLVM PGO."""
import argparse
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import time


def toolchain():
    details = subprocess.check_output(["rustc", "-vV"], text=True)
    host = next(line[6:] for line in details.splitlines() if line.startswith("host: "))
    sysroot = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    tools = sysroot / "lib" / "rustlib" / host / "bin"
    name = "llvm-profdata.exe" if os.name == "nt" else "llvm-profdata"
    merger = os.environ.get("LLVM_PROFDATA") or (
        str(tools / name) if (tools / name).is_file() else shutil.which(name)
    )
    if not merger:
        raise SystemExit("install llvm-tools-preview or set LLVM_PROFDATA")
    return host, merger


def rustflags(host):
    if "CARGO_ENCODED_RUSTFLAGS" in os.environ:
        flags = list(filter(None, os.environ["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")))
    else:
        flags = shlex.split(os.environ.get("RUSTFLAGS", ""))
    if any("profile-use" in f or "profile-generate" in f for f in flags):
        raise SystemExit("remove pre-existing PGO flags before training")
    if host.endswith("linux-gnu") and not any("-fuse-ld=" in f for f in flags):
        flags.append("-Clink-arg=-fuse-ld=mold")
    return flags


def train(manifest, directory, arguments):
    host, merger = toolchain()
    base = rustflags(host)
    manifest = Path(manifest).resolve(strict=True)
    meta = json.loads(subprocess.check_output([
        "cargo", "metadata", "--offline", "--no-deps", "--format-version", "1",
        "--manifest-path", manifest,
    ]))
    bins = [t["name"] for p in meta["packages"]
            if Path(p["manifest_path"]).resolve() == manifest
            for t in p["targets"] if "bin" in t["kind"]]
    if len(bins) != 1:
        raise SystemExit("add exactly one training binary to the generated crate")
    # Never mix old raw profiles with new instrumentation.
    directory = Path(directory).absolute()
    directory.mkdir(mode=0o700, parents=True, exist_ok=False)
    directory = directory.resolve()
    raw = directory / "raw"
    raw.mkdir()
    merged = directory / "merged.profdata"
    timings = {}

    def timed(label, cmd, **kwargs):
        start = time.monotonic_ns()
        subprocess.run(cmd, check=True, **kwargs)
        timings[label] = round((time.monotonic_ns() - start) / 1e6, 3)

    def build(stage, option):
        target = directory / stage
        flags = "\x1f".join([*base, option])
        env = dict(os.environ, CARGO_INCREMENTAL="0", CARGO_ENCODED_RUSTFLAGS=flags)
        timed(stage + "_build_ms", [
            "cargo", "build", "--quiet", "--offline", "--release",
            "--target", host, "--target-dir", target, "--bin", bins[0],
            "--manifest-path", manifest,
        ], env=env)
        filename = bins[0] + (".exe" if os.name == "nt" else "")
        return target / host / "release" / filename

    instrumented = build("instrumented", f"-Cprofile-generate={raw}")
    env = dict(os.environ, LLVM_PROFILE_FILE=str(raw / "%m-%p.profraw"))
    timed("training_ms", [instrumented, *arguments], env=env, stdout=subprocess.DEVNULL)
    if not any(f.stat().st_size for f in raw.glob("*.profraw")):
        raise SystemExit("training did not emit nonempty instrumentation data")
    timed("merge_ms", [merger, "merge", "-o", merged, raw])
    timings["merged_bytes"] = merged.stat().st_size
    optimized = build("optimized", f"-Cprofile-use={merged}")
    timings["binary_bytes"] = optimized.stat().st_size
    return optimized, timings


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("output", type=Path, help="new directory for builds and profiles")
    parser.add_argument("arguments", nargs=argparse.REMAINDER, help="training arguments")
    args = parser.parse_args()
    executable, report = train(args.manifest, args.output, args.arguments)
    report["executable"] = str(executable.relative_to(args.output.resolve()))
    print(json.dumps(report, sort_keys=True))
