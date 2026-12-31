#!/usr/bin/env python3
"""Prepare exact optimizer flush body for bounded projected Kani checking."""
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

SIGNATURE = "    pub fn flush(&mut self, out: &mut String) -> fmt::Result "
EXPECTED_LOOP = """        for (dst, value) in self.pending.drain(..) {
            value.assign(out, dst)?;
        }
        self.ops = 0;
        Ok(())"""
LABEL = "igata_optimizer_flush_order"
VARIANTS = ("positive", "wrong_reverse", "wrong_empty_drain", "wrong_ops", "wrong_failure")
BOUNDS = (4, 16)


def write_json(path: Path, payload: dict) -> None:
    # A completed case is immediately durable as its own small receipt.
    temp = path.with_suffix(path.suffix + ".tmp")
    temp.write_text(json.dumps(payload, indent=2) + "\n")
    temp.replace(path)


def extract(source: str) -> str:
    bodies = re.findall(r"(?m)^" + re.escape(SIGNATURE) + r"(\{[\s\S]*?^    \})", source)
    if len(bodies) != 1 or bodies[0].count(EXPECTED_LOOP) != 1:
        raise ValueError("unsupported or ambiguous flush body")
    return bodies[0]

def ordinary_check(rustc: str, candidate: Path, bad: bool) -> dict:
    with tempfile.TemporaryDirectory(prefix="igata-flush-wiring-") as tmp:
        binary = Path(tmp) / "check"
        compile_run = subprocess.run([rustc, "--test", "--edition=2024", str(candidate),
                                      "-o", str(binary)], capture_output=True, text=True,
                                     timeout=60, check=True)
        run = subprocess.run([str(binary), "--test-threads=1"], capture_output=True,
                             text=True, timeout=60, check=False)
    log = compile_run.stdout + compile_run.stderr + run.stdout + run.stderr
    candidate.with_suffix(".ordinary.log").write_text(log)
    if bad:
        if run.returncode != 101 or "1 failed" not in log or LABEL not in log:
            raise RuntimeError("ordinary mutation was not rejected on its intended label")
    elif run.returncode != 0 or "1 passed; 0 failed" not in log:
        raise RuntimeError("ordinary positive wiring failed")
    return {"exit": run.returncode, "log_sha256": digest(log.encode()), "expected_failure": bad}

def prepare(source: Path, out: Path, rustc: str, bound: int = 16) -> None:
    if bound not in BOUNDS:
        raise ValueError("unsupported explicit projection bound")
    out.mkdir(parents=True, exist_ok=False)
    data = source.read_bytes()
    body = extract(data.decode())
    template = (HERE / "optimizer_flush.rs.in").read_text()
    variants = {
        "positive": body,
        "wrong_reverse": replace_once(body, "pending.drain(..)", "pending.drain(..).rev()"),
        "wrong_empty_drain": replace_once(body, "pending.drain(..)", "pending.drain(..0)"),
        "wrong_ops": replace_once(body, "self.ops = 0;", ""),
        "wrong_failure": replace_once(body, "value.assign(out, dst)?;", "let _ = value.assign(out, dst);"),
    }
    rendered_template = (template.replace("@BOUND@", str(bound))
                         .replace("@COUNT_DOMAIN@", str(bound + 1))
                         .replace("@FAIL_DOMAIN@", str(bound + 2)))
    evidence = {"status": "prepared_not_verified", "source_pin": source_pin(source, data),
                "source_sha256": digest(data), "actual_flush_body_sha256": digest(body.encode()),
                "template_sha256": digest(template.encode()),
                "max_pending_entries": bound, "kani_unwind": 20,
                "ordinary_cases": (bound + 1) * (bound + 2) * 3,
                "ordinary_rustc_version": subprocess.check_output([rustc,"--version"],text=True).strip(),
                "scope": f"exact projected flush control flow, <={bound} deferred tokens and arbitrary destinations/values/ops; injected assign-call observations/failure, not actual String rendering or real pending bound proof",
                "kani_covers_expected": 5, "candidates": {}, "ordinary": {}}
    for name, candidate_body in variants.items():
        candidate = out / (name + ".rs")
        rendered = replace_once(rendered_template, "@FLUSH_BODY@", candidate_body)
        if rendered.count(candidate_body) != 1:
            raise ValueError("flush body not exactly preserved")
        candidate.write_text(rendered)
        evidence["candidates"][candidate.name] = digest(candidate.read_bytes())
        evidence["ordinary"][name] = ordinary_check(rustc, candidate, name != "positive")
    write_json(out / "optimizer_flush_generation.json", evidence)
    print(json.dumps(evidence, indent=2))

def model_check(out: Path, variant: str | None = None, expected_bound: int | None = None) -> None:
    from run import require_result
    generation_path = out / "optimizer_flush_generation.json"
    generation_bytes = generation_path.read_bytes()
    evidence = json.loads(generation_bytes)
    if evidence["status"] != "prepared_not_verified":
        raise ValueError("unexpected generation status")
    if (evidence["max_pending_entries"] not in BOUNDS or evidence["kani_unwind"] != 20
            or evidence["kani_covers_expected"] != 5
            or set(evidence["candidates"]) != {name + ".rs" for name in VARIANTS}):
        raise ValueError("unexpected bounded projection or candidate list")
    if expected_bound is not None and expected_bound != evidence["max_pending_entries"]:
        raise ValueError("requested bound does not match prepared projection")
    for name, expected in evidence["candidates"].items():
        if digest((out / name).read_bytes()) != expected:
            raise ValueError("candidate changed since preparation")
    version = subprocess.check_output(["kani", "--version"], text=True, timeout=30).strip()
    if not re.search(r"\b0\.69\.0\b", version):
        raise RuntimeError("wrong Kani version")
    identity = {"generation_sha256": digest(generation_bytes), "kani_version": version,
                "max_pending_entries": evidence["max_pending_entries"]}
    aggregate = out / "optimizer_flush_kani_evidence.json"
    # Re-running a case invalidates the aggregate until all cases are rechecked.
    aggregate.unlink(missing_ok=True)
    cases = VARIANTS if variant is None else (variant,)
    for name in cases:
        filename = name + ".rs"
        receipt_path = out / (name + ".kani.json")
        log_path = out / (name + ".kani.log")
        case_identity = {**identity, "candidate": filename,
                         "candidate_sha256": evidence["candidates"][filename]}
        # Record pending before invoking a solver. An interruption cannot leave
        # a stale verified receipt, and raw output is written incrementally.
        write_json(receipt_path, {**case_identity, "status": "started_not_verified"})
        print(json.dumps({**case_identity, "status": "started_not_verified"}), flush=True)
        command = ["kani", filename, "--harness", "prove_flush", "--output-format", "regular"]
        try:
            with log_path.open("w") as log_file:
                proc = subprocess.run(command, cwd=out, timeout=360, text=True,
                                      stdout=log_file, stderr=subprocess.STDOUT, check=False)
        except subprocess.TimeoutExpired:
            receipt = {**case_identity, "status": "timeout_not_verified",
                       "command": command, "raw_log_sha256": digest(log_path.read_bytes())}
            write_json(receipt_path, receipt)
            print(json.dumps(receipt), flush=True)
            if variant is not None:
                raise
            continue
        log = log_path.read_text()
        try:
            report = require_result(proc.returncode, log, (LABEL,),
                                    None if name == "positive" else LABEL, 5)
        except RuntimeError:
            receipt = {**case_identity, "status": "unexpected_or_incomplete_not_verified",
                       "command": command, "exit": proc.returncode,
                       "raw_log_sha256": digest(log_path.read_bytes())}
            write_json(receipt_path, receipt)
            print(json.dumps(receipt), flush=True)
            print(log[-8000:], flush=True)
            if variant is not None:
                raise
            continue
        receipt = {**case_identity, "status": "passed_expected_case", "command": command,
                   "raw_log_sha256": digest(log_path.read_bytes()), "report": report}
        write_json(receipt_path, receipt)
        print(json.dumps(receipt), flush=True)

    # Aggregate only after every distinct case has a receipt for the same
    # generation, source, bound, verifier and candidate. Reparse all raw logs
    # using the existing full strict oracle; a missing or incomplete case is
    # never accepted as a bounded proof result.
    reports = {}
    for name in VARIANTS:
        filename = name + ".rs"
        receipt_path = out / (name + ".kani.json")
        if not receipt_path.exists():
            continue
        receipt = json.loads(receipt_path.read_text())
        if receipt["status"] != "passed_expected_case":
            continue
        expected_identity = {**identity, "candidate": filename,
                             "candidate_sha256": evidence["candidates"][filename]}
        if any(receipt.get(key) != value for key, value in expected_identity.items()):
            raise RuntimeError("stale or mismatched per-case evidence")
        log_path = out / (name + ".kani.log")
        if digest(log_path.read_bytes()) != receipt["raw_log_sha256"]:
            raise RuntimeError("case log changed since verification")
        report = require_result(receipt["report"]["exit"], log_path.read_text(), (LABEL,),
                                None if name == "positive" else LABEL, 5)
        if report != receipt["report"]:
            raise RuntimeError("case verification receipt changed")
        reports[name] = report
    if set(reports) == set(VARIANTS):
        evidence.update({"status": "bounded_model_check_passed", "kani_version": version,
                         "generation_sha256": identity["generation_sha256"], "runs": reports})
        write_json(aggregate, evidence)
        print(json.dumps(evidence, indent=2), flush=True)
    elif variant is None:
        raise RuntimeError("full verification is incomplete")
    else:
        print(json.dumps({**identity, "status": "partial_cases_only_not_aggregate_proof",
                          "cases_completed": sorted(reports)}), flush=True)

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source",type=Path,default=HERE.parent.parent / "src/lower/expressions.rs")
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--rustc",default="rustc")
    parser.add_argument("--run-kani",action="store_true")
    parser.add_argument("--bound", type=int, choices=BOUNDS,
                        help="generation scope (default 16) or expected prepared scope; 4 is only a partial theorem")
    parser.add_argument("--variant", choices=VARIANTS,
                        help="run exactly one Kani case in an already prepared output")
    args=parser.parse_args()
    out=args.output.resolve()
    if args.run_kani:
        model_check(out, args.variant, args.bound)
    else:
        if args.variant is not None:
            parser.error("--variant requires --run-kani")
        prepare(args.source.resolve(), out, args.rustc, args.bound if args.bound is not None else 16)

if __name__ == "__main__":
    main()
