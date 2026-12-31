#!/usr/bin/env python3
"""Run the proof output's *ordinary* guest using ordinary offline Cargo.

Invoke under the normal compiler environment, not the Verus toolchain.
This creates an independent consumer/target alongside, not inside, guest.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="existing verify_chain.py --output directory")
    parser.add_argument("--cargo", default="cargo")
    args = parser.parse_args()
    output = args.output.resolve()
    guest = output / "guest"
    evidence = json.loads((output / "evidence.json").read_text())
    part = guest / "src/part0.rs"
    manifest = guest / "Cargo.toml"
    if (sha(part) != evidence["emitted_part_sha256"]
            or sha(manifest) != evidence["ordinary_manifest_sha256"]):
        raise RuntimeError("ordinary emitted source or manifest digest differs from proof evidence")

    consumer = output / "ordinary-consumer"
    (consumer / "src").mkdir(parents=True)
    (consumer / "Cargo.toml").write_text(
        '[package]\nname = "chain-ordinary-consumer"\nversion = "0.1.0"\n'
        'edition = "2024"\n\n[dependencies]\n'
        'igata-guest = { path = "../guest" }\n'
    )
    (consumer / "src/main.rs").write_bytes(
        Path(__file__).with_name("chain_consumer.rs").read_bytes()
    )
    env = dict(os.environ)
    env.update(
        CARGO_TARGET_DIR=str(output / "ordinary-target"),
        CARGO_BUILD_JOBS="1",
        CARGO_INCREMENTAL="0",
        CARGO_PROFILE_DEV_DEBUG="0",
    )
    version = subprocess.check_output([args.cargo, "--version"], text=True, env=env).strip()
    print(version)
    subprocess.run([args.cargo, "generate-lockfile", "--offline"], cwd=consumer, env=env, check=True)
    subprocess.run([args.cargo, "run", "--locked", "--offline", "--quiet"],
                   cwd=consumer, env=env, check=True)
    if (sha(part) != evidence["emitted_part_sha256"]
            or sha(manifest) != evidence["ordinary_manifest_sha256"]):
        raise RuntimeError("ordinary emitted source or manifest digest differs from proof evidence")
    (output / "ordinary-evidence.json").write_text(json.dumps({
        "cargo_version": version,
        "exit": 0,
        "result_and_fuel_cases": 30,
        "emitted_part_sha256": sha(part),
        "ordinary_manifest_sha256": sha(manifest),
    }, indent=2) + "\n")


if __name__ == "__main__":
    main()
