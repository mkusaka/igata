#!/usr/bin/env python3
"""Run positive and intentionally incorrect Kani candidates, fail closed."""
from __future__ import annotations
import argparse
import hashlib
import json
import pathlib
import re
import subprocess

ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
CHECK = re.compile(r"(?m)^\s*Check \d+: [^\n]+\n(.*?)(?=^\s*Check \d+:|^SUMMARY:|\Z)", re.S | re.M)
STATUS = re.compile(r"(?m)^\s*- Status:\s*([A-Z]+)\s*$")
DESCRIPTION = re.compile(r"(?m)^\s*- Description:\s*(.*)$")

def checks(log: str) -> list[tuple[str, str]]:
    out = []
    for block in CHECK.findall(ANSI.sub("", log)):
        status, desc = STATUS.search(block), DESCRIPTION.search(block)
        if status and desc:
            out.append((status.group(1), desc.group(1)))
    return out

def require_result(code: int, log: str, labels: tuple[str, ...],
                   bad: str | None, covers: int) -> dict:
    log = ANSI.sub("", log)
    parsed = checks(log)
    if not parsed or any(status == "UNDETERMINED" for status, _ in parsed):
        raise RuntimeError("missing or undetermined Kani properties")
    if any(status not in {"SUCCESS", "FAILURE", "UNREACHABLE", "SATISFIED"}
           for status, _ in parsed):
        raise RuntimeError("unexpected or unsatisfied Kani properties")
    failures = [desc for status, desc in parsed if status == "FAILURE"]
    if bad is None:
        if code != 0 or "VERIFICATION:- SUCCESSFUL" not in log or failures:
            raise RuntimeError("positive model check did not succeed")
    elif (code != 1 or "VERIFICATION:- FAILED" not in log or len(failures) != 1
          or bad not in failures[0]):
        raise RuntimeError("negative did not reject only the intended property")
    for label in labels:
        # Require the actual property to be checked, rather than accepting a
        # successful summary with an absent or unreachable obligation.
        status = "FAILURE" if label == bad else "SUCCESS"
        matched = [(actual, desc) for actual, desc in parsed if label in desc]
        if len(matched) != 1 or matched[0][0] != status:
            raise RuntimeError(f"missing or wrong status for {label}")
    satisfied = sum(status == "SATISFIED" for status, _ in parsed)
    if satisfied != covers:
        raise RuntimeError(f"expected {covers} reachability covers, got {satisfied}")
    return {"exit": code, "properties": len(parsed), "failures": failures,
            "covers_satisfied": satisfied,
            "log_sha256": hashlib.sha256(log.encode()).hexdigest()}

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=pathlib.Path)
    args = parser.parse_args()
    out = args.output.resolve(strict=True)
    evidence = json.loads((out / "generation.json").read_text())
    if evidence["status"] != "prepared_not_verified":
        raise ValueError("unknown generation status")
    for name, expected in evidence["candidates"].items():
        if hashlib.sha256((out / name).read_bytes()).hexdigest() != expected:
            raise ValueError(f"candidate digest mismatch: {name}")
    version = subprocess.check_output(["kani", "--version"], text=True, timeout=30)
    if not re.search(r"\b0\.69\.0\b", version):
        raise RuntimeError("wrong Kani version")
    leaf = ("igata_chain_leaf_identity",)
    dispatch = ("igata_chain_dispatch_outcome", "igata_chain_unrelated_state")
    jobs = (
        ("positive", "prove_leaf", leaf, None, 0),
        ("positive", "prove_dispatch", dispatch, None, 4),
        ("wrong_value", "prove_leaf", leaf, leaf[0], 0),
        ("wrong_fuel", "prove_dispatch", dispatch, dispatch[0], 4),
    )
    reports = {}
    for candidate, harness, labels, bad, covers in jobs:
        name = f"{candidate}_{harness}"
        proc = subprocess.run(
            ["kani", f"{candidate}.rs", "--harness", harness,
             "--output-format", "regular"], cwd=out, timeout=180,
            text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            check=False)
        (out / f"{name}.log").write_text(proc.stdout)
        print(proc.stdout, end="")
        reports[name] = require_result(proc.returncode, proc.stdout, labels, bad, covers)
    evidence.update({"status": "bounded_model_check_passed", "kani_version": version.strip(),
                     "runs": reports})
    (out / "kani_evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))

if __name__ == "__main__":
    main()
