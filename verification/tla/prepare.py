#!/usr/bin/env python3
"""Fetch and verify an exact upstream Verus-TLA source pin in proof-only output."""
from __future__ import annotations
import argparse
import hashlib
import json
import pathlib
import re
import subprocess

PIN = "ff97d67bd2dd1e3f277dbf182d4c907aa7b0eee8"
BLOBS = {
    "Cargo.toml": "48ac00bf011e0d8873211f324f5f7644fc4b75af",
    "LICENSE": "0067ab9bfb6c7116f42cd087e84b6fc6ab342a55",
    "README.md": "de370168c10f68f165c37e0864bc09fd1b7c84dc",
    "src/action.rs": "73d40cd15b615ca9cfc2714cce8235515d3d801f",
    "src/defs.rs": "cfc80f5a1e8aa10d62509d46d97eb925cca81577",
    "src/lib.rs": "df2fbdffa609b89854364e8b7e9c9a695c0b555f",
    "src/rules.rs": "ee928b02a9a8625e7dbc31bcef840258482bcf76",
    "src/state_machine.rs": "392ab20c8218872a738b9e63b3ad51f554e19572",
}
BASE = f"https://raw.githubusercontent.com/anvil-verifier/verus-tla/{PIN}/"

def git_blob_id(data: bytes) -> str:
    # Git's blob identity includes the content length prefix.
    return hashlib.sha1(f"blob {len(data)}\0".encode() + data).hexdigest()

def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=pathlib.Path)
    parser.add_argument("--verus", required=True, type=pathlib.Path)
    parser.add_argument("--source", type=pathlib.Path,
        help="an already-downloaded exact upstream tree (no network)")
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    output = args.output.resolve()
    verus = args.verus.resolve(strict=True)
    output.mkdir(parents=True, exist_ok=False)
    hashes = {}
    for name, expected in BLOBS.items():
        target = output / name
        target.parent.mkdir(parents=True, exist_ok=True)
        if args.source:
            data = (args.source / name).read_bytes()
        else:
            data = subprocess.check_output(
                ["curl", "--fail", "--show-error", "--silent", "--location",
                 "--proto", "=https", "--tlsv1.2", "--max-time", "30", BASE + name],
                 timeout=35)
        if git_blob_id(data) != expected:
            raise RuntimeError(f"upstream pin blob mismatch: {name}")
        target.write_bytes(data)
        hashes[name] = {"git_blob": expected, "sha256": digest(data), "bytes": len(data)}
    proc = subprocess.run([str(verus), "--crate-type", "lib", "--num-threads", "1",
        "--no-cheating", "src/lib.rs"], cwd=output, timeout=args.timeout,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False)
    print(proc.stdout, end="")
    log = output / "verification.log"
    log.write_text(proc.stdout)
    match = re.search(r"verification results:: (\d+) verified, (\d+) errors", proc.stdout)
    if proc.returncode != 0 or match is None or tuple(map(int, match.groups())) != (145, 0):
        raise RuntimeError("actual upstream Verus-TLA proof did not verify all 145 obligations")
    if any(git_blob_id((output / name).read_bytes()) != expected for name, expected in BLOBS.items()):
        raise RuntimeError("verification changed the pinned upstream sources")
    result = {
        "status": "verified_upstream_library_only",
        "upstream_commit": PIN,
        "upstream_package_version": "0.1.2",
        "mode": "exact upstream source with installed pinned Verus/vstd, no ordinary Cargo dependency",
        "sources": hashes,
        "verifier_version": subprocess.check_output([str(verus), "--version"], text=True).strip(),
        "exit": proc.returncode, "verified": 145, "errors": 0,
        "log_sha256": digest(log.read_bytes()),
        "igata_temporal_model": "separate proof obligation",
    }
    (output / "upstream_evidence.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))

if __name__ == "__main__":
    main()
