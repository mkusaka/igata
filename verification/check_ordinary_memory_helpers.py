#!/usr/bin/env python3
"""Run an ordinary dependency-free consumer of the exact helper-proof guest."""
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
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    guest = output / 'guest'
    proof = json.loads((output / 'evidence.json').read_text())
    checks = { 'src/part0.rs': 'emitted_part_sha256', 'src/runtime.rs': 'native_runtime_source_sha256',
               'src/lib.rs': 'ordinary_library_sha256', 'Cargo.toml': 'ordinary_manifest_sha256' }

    def check() -> dict:
        current = {key: sha(guest / name) for name, key in checks.items()}
        if any(proof[key] != result for key, result in current.items()):
            raise RuntimeError('ordinary source differs from helper proof artifact')
        return current

    check()
    consumer = output / 'ordinary-consumer'
    (consumer / 'src').mkdir(parents=True)
    (consumer / 'Cargo.toml').write_text('[package]\nname = "memory-helper-consumer"\nversion = "0.1.0"\n'
                                         'edition = "2024"\n\n[dependencies]\nigata-guest = { path = "../guest" }\n')
    (consumer / 'src/main.rs').write_bytes(Path(__file__).with_name('memory_helpers_consumer.rs').read_bytes())
    env = dict(os.environ, CARGO_TARGET_DIR=str(output / 'ordinary-target'), CARGO_BUILD_JOBS='1',
               CARGO_INCREMENTAL='0', CARGO_PROFILE_DEV_DEBUG='0')
    version = subprocess.check_output(['cargo', '--version'], text=True, env=env).strip()
    subprocess.run(['cargo', 'generate-lockfile', '--offline'], cwd=consumer, env=env, check=True)
    subprocess.run(['cargo', 'run', '--locked', '--offline', '--quiet'], cwd=consumer, env=env, check=True)
    evidence = {'cargo_version': version, 'exit': 0, 'roundtrip_and_window_cases': 21, **check()}
    (output / 'ordinary-evidence.json').write_text(json.dumps(evidence, indent=2) + '\n')


if __name__ == '__main__':
    main()
