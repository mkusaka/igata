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

def prepare(source: Path, out: Path, rustc: str) -> None:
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
    evidence = {"status": "prepared_not_verified", "source_pin": source_pin(source, data),
                "source_sha256": digest(data), "actual_flush_body_sha256": digest(body.encode()),
                "template_sha256": digest(template.encode()), "ordinary_cases": 918,
                "ordinary_rustc_version": subprocess.check_output([rustc,"--version"],text=True).strip(),
                "scope": "exact projected flush control flow, <=16 deferred tokens and arbitrary destinations/values/ops; injected assign-call observations/failure, not actual String rendering or real pending bound proof",
                "kani_covers_expected": 5, "candidates": {}, "ordinary": {}}
    for name, candidate_body in variants.items():
        candidate = out / (name + ".rs")
        rendered = replace_once(template, "@FLUSH_BODY@", candidate_body)
        if rendered.count(candidate_body) != 1:
            raise ValueError("flush body not exactly preserved")
        candidate.write_text(rendered)
        evidence["candidates"][candidate.name] = digest(candidate.read_bytes())
        evidence["ordinary"][name] = ordinary_check(rustc, candidate, name != "positive")
    (out / "optimizer_flush_generation.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))

def model_check(out: Path) -> None:
    from run import require_result
    evidence = json.loads((out / "optimizer_flush_generation.json").read_text())
    if evidence["status"] != "prepared_not_verified":
        raise ValueError("unexpected generation status")
    for name, expected in evidence["candidates"].items():
        if digest((out / name).read_bytes()) != expected:
            raise ValueError("candidate changed since preparation")
    version = subprocess.check_output(["kani", "--version"],text=True,timeout=30).strip()
    if not re.search(r"\b0\.69\.0\b", version):
        raise RuntimeError("wrong Kani version")
    reports = {}
    for filename in evidence["candidates"]:
        name = Path(filename).stem
        proc = subprocess.run(["kani",filename,"--harness","prove_flush","--output-format","regular"],
                              cwd=out,timeout=360,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=False)
        (out / (name+".kani.log")).write_text(proc.stdout)
        reports[name] = require_result(proc.returncode,proc.stdout,(LABEL,),
                                       None if name == "positive" else LABEL,5)
    evidence.update({"status":"bounded_model_check_passed","kani_version":version,"runs":reports})
    (out / "optimizer_flush_kani_evidence.json").write_text(json.dumps(evidence,indent=2)+"\n")
    print(json.dumps(evidence,indent=2))

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source",type=Path,default=HERE.parent.parent / "src/lower/expressions.rs")
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--rustc",default="rustc")
    parser.add_argument("--run-kani",action="store_true")
    args=parser.parse_args()
    out=args.output.resolve()
    if args.run_kani: model_check(out)
    else: prepare(args.source.resolve(),out,args.rustc)

if __name__ == "__main__":
    main()
