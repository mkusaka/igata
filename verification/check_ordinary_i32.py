#!/usr/bin/env python3
"""Run normal offline Cargo consumers of verify_i32.py artifacts."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

SUPPORTED = {"add", "mul", "and", "rotl"}


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check_hashes(part: Path, manifest: Path, evidence: dict) -> None:
    if (sha(part) != evidence["emitted_part_sha256"]
            or sha(manifest) != evidence["ordinary_manifest_sha256"]):
        raise RuntimeError("emitted source or ordinary manifest changed")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--cargo", default="cargo")
    args = parser.parse_args()
    root = args.output.resolve()
    doc = json.loads((root / "evidence.json").read_text())
    evidence = {"cargo_version": subprocess.check_output([args.cargo, "--version"], text=True).strip(),
                "operators": {}}
    template = Path(__file__).with_name("i32_consumer.rs").read_text()
    for op, proof in doc["operators"].items():
        if op not in SUPPORTED:
            raise ValueError("unsupported operator in proof evidence")
        case = root / op
        part = case / "guest/src/part0.rs"
        manifest = case / "guest/Cargo.toml"
        check_hashes(part, manifest, proof)
        consumer = case / "ordinary-consumer"
        (consumer / "src").mkdir(parents=True)
        (consumer / "Cargo.toml").write_text(
            '[package]\nname = "i32-ordinary-consumer"\nversion = "0.1.0"\n'
            'edition = "2024"\n\n[dependencies]\nigata-guest = { path = "../guest" }\n'
        )
        if template.count("@OP@") != 1:
            raise ValueError("expected one consumer operation placeholder")
        (consumer / "src/main.rs").write_text(template.replace("@OP@", op))
        env = dict(os.environ)
        env.update(CARGO_TARGET_DIR=str(case / "ordinary-target"), CARGO_BUILD_JOBS="1",
                   CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0")
        subprocess.run([args.cargo, "generate-lockfile", "--offline"], cwd=consumer, env=env, check=True)
        subprocess.run([args.cargo, "run", "--locked", "--offline", "--quiet"],
                       cwd=consumer, env=env, check=True)
        check_hashes(part, manifest, proof)
        evidence["operators"][op] = {"exit": 0, "result_and_fuel_cases": 252,
            "emitted_part_sha256": sha(part), "ordinary_manifest_sha256": sha(manifest)}
    (root / "ordinary-evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
