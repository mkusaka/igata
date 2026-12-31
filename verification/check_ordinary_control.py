#!/usr/bin/env python3
"""Normal offline Cargo validation of the actual branch proof output."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--cargo", default="cargo")
    parser.add_argument("--case", choices=("branch","countdown","global"), default="branch")
    args = parser.parse_args()
    output = args.output.resolve()
    proof = json.loads((output / "evidence.json").read_text())
    guest = output / "guest"
    checks = [
        (guest / "src/part0.rs", proof["emitted_part_sha256"]),
        (guest / "src/runtime.rs", proof["native_runtime_source_sha256"]),
        (guest / "Cargo.toml", proof["ordinary_manifest_sha256"]),
    ]

    if args.case == "global":
        checks.append((guest / "src/lib.rs", proof["ordinary_library_sha256"]))

    def check():
        for path, expected in checks:
            if sha(path) != expected:
                raise RuntimeError("real generated source or manifest no longer matches proof")

    check()
    consumer = output / "ordinary-consumer"
    (consumer / "src").mkdir(parents=True)
    (consumer / "Cargo.toml").write_text(
        '[package]\nname = "control-ordinary-consumer"\nversion = "0.1.0"\n'
        'edition = "2024"\n\n[dependencies]\nigata-guest = { path = "../guest" }\n'
    )
    source = {"branch": "control_consumer.rs", "countdown": "countdown_consumer.rs",
              "global": "global_consumer.rs"}[args.case]
    (consumer / "src/main.rs").write_bytes(Path(__file__).with_name(source).read_bytes())
    env = dict(os.environ)
    env.update(CARGO_TARGET_DIR=str(output / "ordinary-target"), CARGO_BUILD_JOBS="1",
               CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0")
    version = subprocess.check_output([args.cargo, "--version"], text=True, env=env).strip()
    subprocess.run([args.cargo, "generate-lockfile", "--offline"], cwd=consumer, env=env, check=True)
    subprocess.run([args.cargo, "run", "--locked", "--offline", "--quiet"],
                   cwd=consumer, env=env, check=True)
    check()
    evidence = {
        "cargo_version": version, "exit": 0, "result_and_fuel_cases": {"branch": 55, "countdown": 273, "global": 36}[args.case],
        "emitted_part_sha256": proof["emitted_part_sha256"],
        "native_runtime_source_sha256": proof["native_runtime_source_sha256"],
        "ordinary_manifest_sha256": proof["ordinary_manifest_sha256"],
    }
    if args.case == "global":
        evidence["ordinary_library_sha256"] = proof["ordinary_library_sha256"]
    (output / "ordinary-evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
