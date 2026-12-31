#!/usr/bin/env python3
"""Generate Kani candidates from the actual chain emitted by the selected Igata."""
from __future__ import annotations

import argparse
import json
import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE.parent))
from verify_chain import (ROOT, chain_fixture, digest, function_parts,
                          LEAF_SIG, DISPATCH_SIG, replace_once)
from verify_control import tick_tail

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--igata-bin", required=True, type=pathlib.Path)
    parser.add_argument("--output", required=True, type=pathlib.Path)
    parser.add_argument("--compiler-source-revision", required=True,
                        help="record the independently established compiler build revision")
    args = parser.parse_args()
    compiler = args.igata_bin.resolve(strict=True)
    compiler_revision = subprocess.check_output(
        ["git", "rev-parse", "--verify", args.compiler_source_revision + "^{commit}"],
        cwd=ROOT, text=True).strip()
    subprocess.run(["git", "diff", "--exit-code", compiler_revision, "--",
                    "src", "Cargo.toml", "Cargo.lock", ".cargo"], cwd=ROOT, check=True)
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    wat = output / "chain.wat"
    wat.write_bytes(chain_fixture())
    guest = output / "guest"
    subprocess.run([str(compiler), "compile", str(wat), "-o", str(guest)],
                   timeout=120, check=True)
    parts = sorted((guest / "src").glob("part*.rs"))
    if len(parts) != 1:
        raise ValueError("expected exactly one emitted part")
    part = parts[0].read_bytes()
    runtime = (guest / "src" / "runtime.rs").read_bytes()
    manifest = (guest / "Cargo.toml").read_bytes()
    leaf = "".join(function_parts(part.decode(), LEAF_SIG))
    dispatch = "".join(function_parts(part.decode(), DISPATCH_SIG))
    whole_tick, tail = tick_tail(runtime.decode())
    if not tail.endswith("}"):
        raise ValueError("unrecognized native fuel tail")
    template = (HERE / "harness.rs.in").read_text()
    def candidate(leaf_code: str, dispatch_code: str) -> str:
        return replace_once(
            replace_once(replace_once(template, "// @EMITTED_LEAF@", leaf_code),
                         "// @EMITTED_DISPATCH@", dispatch_code),
            "// @TICK_TAIL@", tail)
    candidates = {
        "positive": candidate(leaf, dispatch),
        "wrong_value": candidate(replace_once(leaf,
            "x[1]=x[0] as u32 as u64;", "x[1]=(x[0] as u32 as u64)^1;"),
            dispatch),
        "wrong_fuel": candidate(leaf,
            replace_once(dispatch, "rt.tick(9)?;", "rt.tick(8)?;")),
    }
    files = {}
    for name, source in candidates.items():
        path = output / f"{name}.rs"
        path.write_text(source)
        files[path.name] = digest(path.read_bytes())
    # Exact body reinsertion is a fail-closed invariance check, not a verifier.
    if not all(candidates["positive"].count(body) == 1
               for body in (leaf, dispatch, tail)):
        raise ValueError("positive candidate does not uniquely contain actual bodies")
    if (parts[0].read_bytes() != part or
        (guest / "src" / "runtime.rs").read_bytes() != runtime or
        (guest / "Cargo.toml").read_bytes() != manifest):
        raise ValueError("generated executable source was changed")
    evidence = {
        "status": "prepared_not_verified",
        "source_revision": subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        "compiler_source_revision": compiler_revision,
        "compiler_sha256": digest(compiler.read_bytes()),
        "wat_sha256": digest(wat.read_bytes()),
        "emitted_part_sha256": digest(part),
        "emitted_runtime_sha256": digest(runtime),
        "emitted_manifest_sha256": digest(manifest),
        "actual_leaf_sha256": digest(leaf.encode()),
        "actual_dispatch_sha256": digest(dispatch.encode()),
        "actual_tick_sha256": digest(whole_tick.encode()),
        "copied_tick_tail_sha256": digest(tail.encode()),
        "harness_template_sha256": digest(template.encode()),
        "candidates": files,
        "scope": "fixed source chain, 3 low slots, 2 high slots, 4 memory bytes, "
                 "2 globals, u64 symbolic values and fuel, no external polling",
        "unwind_bound": 32,
    }
    (output / "generation.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))

if __name__ == "__main__":
    main()
