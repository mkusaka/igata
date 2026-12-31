#!/usr/bin/env python3
"""Prepare exact optimizer same-slot predicate for isolated Kani checking.

The ordinary test is finite extraction/wiring evidence only. The Kani
action requires D's existing pinned verifier and strict result parser.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE.parent))
from verify_optimizer_selector import digest, replace_once, source_pin

EXPECTED_ENUM = """enum Value {
    Slot(usize),
    Word(usize),
    Bits(u64),
    Term(String),
    Choice(String),
    WordChoice(String),
}"""
EXPECTED_SAME = (
    "    let same =\n"
    "        matches!((lhs,rhs),(Value::Slot(a),Value::Slot(b))|(Value::Word(a),Value::Word(b)) if a==b);"
)
LABEL = "igata_optimizer_same_slot_predicate"

def extract(source: str) -> tuple[str, str]:
    if source.count(EXPECTED_ENUM) != 1:
        raise ValueError("unrecognized or ambiguous Value enum")
    start = source.index("fn reduce(tag: u8, lhs: &Value, rhs: &Value)")
    stop = source.index("fn safe_divisor(tag: u8, n: u64)", start)
    if source[start:stop].count(EXPECTED_SAME) != 1:
        raise ValueError("unrecognized or ambiguous reduce same predicate")
    return EXPECTED_ENUM, EXPECTED_SAME

def ordinary_check(rustc: str, candidate: Path, bad: bool) -> dict:
    with tempfile.TemporaryDirectory(prefix="igata-same-ordinary-") as tmp:
        binary = Path(tmp) / "check"
        compile_run = subprocess.run([rustc, "--test", "--edition=2024", str(candidate),
                                      "-o", str(binary)], capture_output=True,
                                     text=True, timeout=60, check=True)
        run = subprocess.run([str(binary), "--test-threads=1"], capture_output=True,
                             text=True, timeout=60, check=False)
    log = run.stdout + run.stderr
    candidate.with_suffix(".ordinary.log").write_text(compile_run.stdout + compile_run.stderr + log)
    if bad:
        if run.returncode != 101 or "1 failed" not in log or LABEL not in log:
            raise RuntimeError("ordinary mutation did not fail the intended check")
    elif run.returncode != 0 or "1 passed; 0 failed" not in log:
        raise RuntimeError("ordinary positive failed")
    return {"exit": run.returncode, "log_sha256": digest(log.encode()),
            "expected_failure": bad, "scope": "finite ordinary wiring, not Kani"}

def prepare(source: Path, out: Path, rustc: str) -> None:
    out.mkdir(parents=True, exist_ok=False)
    data = source.read_bytes()
    value_enum, same = extract(data.decode())
    template = (HERE / "optimizer_same_slot.rs.in").read_text()
    variants = {
        "positive": same,
        "wrong_index": replace_once(same, "if a==b", "if a!=b"),
        "wrong_word_alias": replace_once(same, "(Value::Word(a),Value::Word(b))",
            "(Value::Word(a),Value::Word(b))|(Value::Slot(a),Value::Word(b))"),
        "wrong_term_alias": replace_once(same, "if a==b);",
            "if a==b) || matches!((lhs,rhs),(Value::Term(_),Value::Term(_)));"),
    }
    pin = source_pin(source, data)
    evidence = {"status": "prepared_not_verified", "source_pin": pin,
                "source_sha256": digest(data), "actual_enum_sha256": digest(value_enum.encode()),
                "actual_same_statement_sha256": digest(same.encode()),
                "template_sha256": digest(template.encode()),
                "ordinary_rustc_version": subprocess.check_output([rustc, "--version"], text=True).strip(),
                "scope": "same predicate only; six real Value variants; arbitrary usize slot indices and u64 bits; text payloads empty and not inspected; no slot-version/effect/lifetime invariant",
                "ordinary_cases": 1296, "kani_covers_expected": 5, "candidates": {}, "ordinary": {}}
    for name, statement in variants.items():
        candidate = out / (name + ".rs")
        code = replace_once(replace_once(template, "@VALUE_ENUM@", value_enum),
                            "@SAME_STATEMENT@", statement)
        if code.count(value_enum) != 1 or code.count(statement) != 1:
            raise ValueError("inserted source body not uniquely preserved")
        candidate.write_text(code)
        evidence["candidates"][candidate.name] = digest(candidate.read_bytes())
        evidence["ordinary"][name] = ordinary_check(rustc, candidate, name != "positive")
    (out / "optimizer_generation.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))

def model_check(out: Path) -> None:
    # Use the common strict result inspector from the existing Kani lane.
    from run import require_result
    evidence = json.loads((out / "optimizer_generation.json").read_text())
    if evidence["status"] != "prepared_not_verified":
        raise ValueError("unknown generation status")
    for name, expected in evidence["candidates"].items():
        if digest((out / name).read_bytes()) != expected:
            raise ValueError("candidate changed after preparation")
    version = subprocess.check_output(["kani", "--version"], text=True, timeout=30).strip()
    if not re.search(r"\b0\.69\.0\b", version):
        raise RuntimeError("wrong Kani verifier version")
    reports = {}
    for candidate in ("positive", "wrong_index", "wrong_word_alias", "wrong_term_alias"):
        proc = subprocess.run(["kani", candidate + ".rs", "--harness", "prove_same_slot",
                               "--output-format", "regular"], cwd=out, timeout=180,
                              text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
        (out / (candidate + ".kani.log")).write_text(proc.stdout)
        reports[candidate] = require_result(proc.returncode, proc.stdout, (LABEL,),
                                            None if candidate == "positive" else LABEL, 5)
    evidence.update({"status": "bounded_model_check_passed", "kani_version": version, "runs": reports})
    (out / "optimizer_kani_evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=HERE.parent.parent / "src/lower/expressions.rs")
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--rustc", default="rustc")
    parser.add_argument("--run-kani", action="store_true")
    args = parser.parse_args()
    out = args.output.resolve()
    if args.run_kani:
        model_check(out)
    else:
        prepare(args.source.resolve(), out, args.rustc)

if __name__ == "__main__":
    main()
